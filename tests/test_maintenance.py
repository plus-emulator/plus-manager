import fcntl
import gzip
import io
import json
import os
import shutil
import stat
import subprocess
import tarfile
import tempfile
import unittest
import zipfile
from collections import namedtuple
from pathlib import Path
from unittest.mock import ANY, call, patch

from scripts import maintenance as jobs


STAMP = "20261212-041234-123456789"
SAFETY = "20261213-000000-000000001"
DUMP = gzip.compress(
    b"-- MariaDB dump\n-- Host: localhost    Database: plus\nCREATE TABLE t (id int);\n"
    b"-- Dump completed on 2026-12-14 12:00:00\n"
)


class MaintenanceTests(unittest.TestCase):
    def setUp(self):
        temporary = tempfile.TemporaryDirectory()
        self.addCleanup(temporary.cleanup)
        self.root = Path(temporary.name)
        self.hotel = self.root / "hotel"
        self.backups = self.root / "backups"
        self.nightly = self.backups / "nightly"
        self.nightly.mkdir(parents=True, mode=0o700)
        self.backups.chmod(0o700)
        self.archive = self.root / "assets.zip"
        for name, value in {
            "HOTEL": self.hotel,
            "BACKUPS": self.backups,
            "LOCK": self.root / "installer.lock",
            "OWNER": os.getuid(),
        }.items():
            override = patch.object(jobs, name, value, create=True)
            override.start()
            self.addCleanup(override.stop)
        self.command = patch.object(jobs, "command", create=True)
        self.calls = self.command.start()
        self.addCleanup(self.command.stop)

    def test_bad_arguments_are_refused_before_any_system_call(self):
        for action, target in [
            ("--help", None), ("restore", "../x"), ("assets", ""),
            ("update", STAMP), ("backup", "--help"), ("rollback", "latest"),
            ("restore", "20261212-041234-123456789\n"),
        ]:
            with self.assertRaises(ValueError):
                jobs.validate(action, target)
        self.calls.assert_not_called()

    def test_inventory_lists_complete_backups_without_offering_rollback(self):
        for name in [STAMP, STAMP + ".partial", "20261211-041234-123456789"]:
            folder = self.nightly / name
            folder.mkdir(mode=0o700)
            if name.startswith("20261212"):
                (folder / "database.sql.gz").write_bytes(b"dump")
                (folder / "hotel.tar.gz").write_bytes(b"hotel")
        (self.nightly / "20261210-041234-123456789").symlink_to(self.nightly / STAMP)
        snapshot = self.backups / STAMP
        snapshot.mkdir(mode=0o700)
        (snapshot / "files.tar.gz").write_bytes(b"files")
        (snapshot / "database.sql.gz").write_bytes(b"dump")
        self.assertEqual(jobs.inventory(), {
            "backups": [{"id": STAMP, "bytes": 9, "assets": False}],
            "rollback": None,
        })

    def install_assets(self):
        paths = ["hotel-files/assets/figure/hat.hab", "hotel-files/assets/furniture/chair.hab",
                 "hotel-files/gamedata/FigureMap.json", "hotel-files/gamedata/FigureData.json",
                 "hotel-files/gamedata/FurnitureData.json", "emulator/Config/figuredata.xml"]
        for path in paths + ["emulator/Config/config.json", "hotel-files/assets/figure/ignore.php"]:
            file = self.hotel / path
            file.parent.mkdir(parents=True, exist_ok=True)
            file.write_bytes(b"original")
        return paths

    def test_asset_backup_and_recovery_only_cover_installed_game_data(self):
        paths = self.install_assets()
        jobs.save_assets(self.archive)
        with zipfile.ZipFile(self.archive) as saved:
            self.assertCountEqual(saved.namelist(), paths)
        for path in paths:
            (self.hotel / path).write_bytes(b"changed")
        jobs.restore_assets(self.archive)
        for path in paths:
            self.assertEqual((self.hotel / path).read_bytes(), b"original")

    def test_backup_and_restore_include_only_png_files_in_the_icons_directory(self):
        self.install_assets()
        icons = self.hotel / "hotel-files/c_images/hof_furni/icons"
        icons.mkdir(parents=True)
        for name in ["chair_icon.png", "chair.hab", "chair.php"]:
            (icons / name).write_bytes(b"original")
        jobs.save_assets(self.archive)
        for file in icons.iterdir():
            file.write_bytes(b"changed")
        jobs.restore_assets(self.archive)
        self.assertEqual((icons / "chair_icon.png").read_bytes(), b"original")
        self.assertEqual((icons / "chair.hab").read_bytes(), b"changed")
        self.assertEqual((icons / "chair.php").read_bytes(), b"changed")

    def test_backup_rejects_a_symlink_in_the_optional_icon_path(self):
        self.install_assets()
        (self.hotel / "hotel-files/c_images").symlink_to(self.root)
        with self.assertRaises(OSError):
            jobs.save_assets(self.archive)

    def test_restore_keeps_private_permissions_and_drops_special_bits(self):
        name = "emulator/Config/figuredata.xml"
        file = self.hotel / name
        file.parent.mkdir(parents=True)
        with zipfile.ZipFile(self.archive, "w") as archive:
            archive.writestr(name, b"restored")
        for mode, expected in [(0o600, 0o600), (0o640, 0o640), (0o660, 0o660), (0o4750, 0o640)]:
            with self.subTest(mode=mode):
                file.write_bytes(b"old")
                file.chmod(mode)
                jobs.restore_assets(self.archive)
                self.assertEqual(file.read_bytes(), b"restored")
                self.assertEqual(stat.S_IMODE(file.stat().st_mode), expected)

    def test_restore_refuses_unlisted_paths_and_symlinked_directories(self):
        outside = self.root / "outside"
        outside.mkdir()
        (self.hotel / "emulator").mkdir(parents=True)
        (self.hotel / "emulator/Config").symlink_to(outside)
        for name in ["emulator/Config/figuredata.xml", "../outside/file", "emulator/Config/config.json"]:
            with zipfile.ZipFile(self.archive, "w") as archive:
                archive.writestr(name, b"unsafe")
            with self.assertRaises((ValueError, OSError)):
                jobs.restore_assets(self.archive)
        self.assertEqual(list(outside.iterdir()), [])

    def test_stale_rollback_and_missing_backups_do_not_run_the_installer(self):
        for action in ["rollback", "restore", "assets"]:
            with self.assertRaises(ValueError):
                jobs.run_job(action, STAMP)
        self.calls.assert_not_called()

    def test_check_reports_available_updates_without_exposing_process_output(self):
        self.calls.return_value = b"secret\n  Install the update with: sudo plusemu-update\n"
        self.assertEqual(jobs.run_job("check", None), "available")
        self.assertEqual(self.calls.call_args.args[0], ["/usr/local/sbin/plusemu-update", "--check"])
        self.calls.return_value = b"Everything is up to date.\n"
        self.assertEqual(jobs.run_job("check", None), "current")

    def test_update_aborts_when_a_safety_backup_fails(self):
        self.install_assets()
        self.calls.side_effect = subprocess.CalledProcessError(1, ["backup"])
        with self.assertRaises(subprocess.CalledProcessError):
            jobs.run_job("update", None)
        self.calls.assert_called_once_with(["/usr/local/sbin/plusemu-backup", "--manager-assets", ANY])
        self.assertEqual(list(self.backups.iterdir()), [self.nightly])

    def test_manager_assets_are_ready_when_the_installer_uploads(self):
        paths = self.install_assets()
        folder = self.nightly / STAMP

        def installer(args):
            self.assertEqual(args[:2], [jobs.BACKUP, "--manager-assets"])
            staging = self.backups / args[2]
            jobs.private(staging)
            folder.mkdir(mode=0o700)
            (folder / jobs.DATABASE).write_bytes(b"dump")
            (staging / jobs.ASSETS).rename(folder / jobs.ASSETS)
            with zipfile.ZipFile(folder / jobs.ASSETS) as saved:
                self.assertCountEqual(saved.namelist(), paths)

        self.calls.side_effect = installer
        self.assertEqual(jobs.run_job("backup", None), "succeeded")
        self.calls.assert_called_once()
        self.assertTrue(jobs.inventory()["backups"][0]["assets"])
        self.assertEqual(jobs.inventory()["backups"][0]["scope"], "all")
        self.assertEqual(list(self.backups.iterdir()), [self.nightly])

    def test_partial_backups_only_offer_the_selected_restore(self):
        executable = self.root / "plusemu-backup"
        executable.write_text("#!/bin/bash\n# --manager-scope\n")
        executable.chmod(0o700)
        folder = self.nightly / STAMP

        def installer(args):
            folder.mkdir(mode=0o700)
            if args[2] == "database":
                self.assertEqual(args, [str(executable), "--manager-scope", "database"])
                (folder / jobs.DATABASE).write_bytes(b"dump")
            else:
                self.assertEqual(args[:4], [str(executable), "--manager-scope", "files", "--manager-assets"])
                (self.backups / args[4] / jobs.ASSETS).rename(folder / jobs.ASSETS)
                (folder / "hotel.tar.gz").write_bytes(b"hotel")
                (folder / "settings.tar.gz").write_bytes(b"settings")

        self.calls.side_effect = installer
        with patch.object(jobs, "BACKUP", str(executable)), patch.object(jobs, "trusted_file"):
            self.assertEqual(jobs.run_job("backup", "database"), "succeeded")
            self.assertEqual(jobs.inventory()["backups"][0]["scope"], "database")
            jobs.require_target("restore", STAMP)
            with self.assertRaises(ValueError):
                jobs.require_target("assets", STAMP)

            folder.rename(self.nightly / "20261211-041234-123456789")
            self.install_assets()
            self.assertEqual(jobs.run_job("backup", "files"), "succeeded")
            self.assertEqual(jobs.inventory()["backups"][0]["scope"], "files")
            jobs.require_target("assets", STAMP)
            with self.assertRaises(ValueError):
                jobs.require_target("restore", STAMP)

    def test_old_installer_cannot_silently_create_a_full_backup(self):
        executable = self.root / "plusemu-backup"
        executable.write_text("#!/bin/bash\nexit 0\n")
        executable.chmod(0o700)
        with patch.object(jobs, "BACKUP", str(executable)), patch.object(jobs, "trusted_file"):
            for scope in ("files", "database"):
                with self.assertRaises(ValueError):
                    jobs.run_job("backup", scope)
        self.calls.assert_not_called()

    def test_missing_installer_disables_selection_without_breaking_status(self):
        with patch.object(jobs, "BACKUP", str(self.root / "missing")):
            self.assertFalse(jobs.selective_backups())
            with self.assertRaises(ValueError):
                jobs.run_job("backup", "files")
        self.calls.assert_not_called()

    def test_failed_upload_is_distinct_from_failed_local_backup(self):
        self.install_assets()
        self.calls.side_effect = subprocess.CalledProcessError(74, [jobs.BACKUP])
        with patch.object(jobs, "STATE", self.root):
            jobs.write_job({"action": "backup", "target": None, "state": "running"})
            with self.assertRaises(subprocess.CalledProcessError):
                jobs.worker()
            self.assertEqual(jobs.last_job()["state"], "upload_failed")

    def test_older_installers_still_keep_local_assets(self):
        paths = self.install_assets()
        folder = self.nightly / STAMP

        def installer(args):
            folder.mkdir(mode=0o700)
            (folder / jobs.DATABASE).write_bytes(b"dump")

        self.calls.side_effect = installer
        self.assertEqual(jobs.create_backup(), folder)
        with zipfile.ZipFile(folder / jobs.ASSETS) as saved:
            self.assertCountEqual(saved.namelist(), paths)

    def pack(self, members):
        archive = self.root / "upload.tar"
        with tarfile.open(archive, "w") as tar:
            for name, data in members:
                info = name if isinstance(name, tarfile.TarInfo) else tarfile.TarInfo(name)
                info.size = len(data)
                tar.addfile(info, io.BytesIO(data))
        return archive

    def asset_archive(self):
        self.install_assets()
        jobs.save_assets(self.archive)
        return self.archive.read_bytes()

    def uploaded(self, members):
        archive = self.pack(members)

        def download(target, folder):
            self.assertEqual(target, STAMP)
            jobs.private(folder)
            return Path(shutil.copy(archive, folder / "archive.tar"))

        return patch.object(jobs, "download", side_effect=download)

    def safety_backup(self):
        def create():
            folder = self.nightly / SAFETY
            folder.mkdir(mode=0o700)
            (folder / jobs.DATABASE).write_bytes(DUMP)
            shutil.copy(self.archive, folder / jobs.ASSETS)
            return folder

        return patch.object(jobs, "create_backup", side_effect=create)

    def test_recover_requests_name_an_archive_and_the_data_it_holds(self):
        for target, parts in [
            (STAMP, "database"), (STAMP, "assets"), (STAMP, "all"),
            (STAMP + "-database", "database"), (STAMP + "-files", "assets"),
        ]:
            jobs.validate("recover", target, parts)
        for action, target, parts in [
            ("recover", STAMP, None), ("recover", STAMP, "files"), ("recover", STAMP, "--help"),
            ("recover", STAMP + "-database", "assets"), ("recover", STAMP + "-database", "all"),
            ("recover", STAMP + "-files", "database"), ("recover", STAMP + "-files", "all"),
            ("recover", "../x", "database"), ("recover", "20261212-041234", "database"),
            ("recover", STAMP + "-other", "database"), ("recover", STAMP + "\n", "database"),
            ("recover", None, "database"), ("restore", STAMP, "database"), ("backup", "database", "all"),
        ]:
            with self.assertRaises(ValueError):
                jobs.validate(action, target, parts)
        self.calls.assert_not_called()

    def test_unpacking_takes_only_the_selected_files(self):
        archive = self.pack([
            (jobs.DATABASE, DUMP), ("hotel.tar.gz", b"hotel"), ("settings.tar.gz", b"settings"),
            (jobs.ASSETS, b"assets"),
        ])
        folder = self.backups / "recover"
        folder.mkdir(mode=0o700)
        self.assertEqual(jobs.unpack(archive, (jobs.DATABASE,), folder), [folder / jobs.DATABASE])
        self.assertEqual([file.name for file in folder.iterdir()], [jobs.DATABASE])
        self.assertEqual((folder / jobs.DATABASE).read_bytes(), DUMP)
        self.assertEqual(stat.S_IMODE((folder / jobs.DATABASE).stat().st_mode), 0o600)

    def test_unpacking_refuses_unexpected_archives(self):
        link = tarfile.TarInfo(jobs.DATABASE)
        link.type = tarfile.SYMTYPE
        link.linkname = "/etc/shadow"
        folder = self.backups / "recover"
        folder.mkdir(mode=0o700)
        hard = tarfile.TarInfo(jobs.DATABASE)
        hard.type = tarfile.LNKTYPE
        hard.linkname = "hotel.tar.gz"
        directory = tarfile.TarInfo(jobs.DATABASE)
        directory.type = tarfile.DIRTYPE
        sparse = tarfile.TarInfo("GNUSparseFile.0/" + jobs.DATABASE)
        sparse.pax_headers = {
            "GNU.sparse.major": "1", "GNU.sparse.minor": "0",
            "GNU.sparse.name": jobs.DATABASE, "GNU.sparse.realsize": "4096",
        }
        for members in [
            [(link, b"")],
            [("hotel.tar.gz", b"hotel"), (hard, b"")],
            [(directory, b"")],
            [(sparse, b"1\n0\n8\n".ljust(512, b"\0") + b"x" * 8)],
            [("../" + jobs.DATABASE, DUMP)],
            [("/" + jobs.DATABASE, DUMP)],
            [(jobs.DATABASE, DUMP), ("run.sh", b"id")],
            [(jobs.DATABASE, DUMP), (jobs.DATABASE, DUMP)],
        ]:
            with self.assertRaises(ValueError) as refused:
                jobs.unpack(self.pack(members), (jobs.DATABASE,), folder)
            self.assertNotIsInstance(refused.exception, jobs.Missing)
            self.assertEqual(list(folder.iterdir()), [])
        with self.assertRaises(jobs.Missing):
            jobs.unpack(self.pack([(jobs.DATABASE, DUMP)]), (jobs.DATABASE, jobs.ASSETS), folder)
        self.assertEqual(list(folder.iterdir()), [])
        compressed = self.root / "upload.tar"
        with tarfile.open(compressed, "w:gz") as tar:
            info = tarfile.TarInfo(jobs.DATABASE)
            info.size = len(DUMP)
            tar.addfile(info, io.BytesIO(DUMP))
        with self.assertRaises(ValueError):
            jobs.unpack(compressed, (jobs.DATABASE,), folder)
        oversized = tarfile.TarInfo(jobs.DATABASE)
        oversized.size = 10 ** 9
        (self.root / "upload.tar").write_bytes(oversized.tobuf() + DUMP)
        with self.assertRaises(ValueError):
            jobs.unpack(self.root / "upload.tar", (jobs.DATABASE,), folder)
        self.assertEqual(list(folder.iterdir()), [])

    def test_download_checks_free_space_before_fetching_from_the_bucket(self):
        settings = self.root / "r2.conf"
        settings.write_text("# bucket = hotel-backups\n[r2]\ntype = s3\n")
        folder = self.backups / "recover"
        folder.mkdir(mode=0o700)
        remote = f"r2:hotel-backups/plusemu/{STAMP}-database.tar"
        rclone = [jobs.RCLONE, "--config", str(settings)]
        usage = namedtuple("usage", "total used free")

        def storage(args, capture=False):
            if args[3] == "lsjson":
                return json.dumps({"Path": STAMP + "-database.tar", "Size": 1000, "IsDir": False}).encode()
            Path(args[-1]).write_bytes(b"x" * 1000)

        self.calls.side_effect = storage
        with patch.object(jobs, "R2", settings):
            self.assertEqual(jobs.bucket(), "hotel-backups")
            with patch.object(shutil, "disk_usage", return_value=usage(0, 0, jobs.MINIMUM_FREE_BYTES + 1999)):
                with self.assertRaises(OSError):
                    jobs.download(STAMP + "-database", folder)
            self.calls.assert_called_once_with([*rclone, "lsjson", "--stat", remote], capture=True)
            with patch.object(shutil, "disk_usage", return_value=usage(0, 0, jobs.MINIMUM_FREE_BYTES + 2000)):
                archive = jobs.download(STAMP + "-database", folder)
            self.assertEqual(
                self.calls.call_args_list[-1],
                call([*rclone, "copyto", "--max-transfer", "1000B", "--cutoff-mode", "hard", remote, str(archive)]),
            )
            self.assertEqual(archive.parent, folder)

            settings.write_text("# bucket = ../other\n")
            with self.assertRaises(ValueError):
                jobs.download(STAMP, folder)
            self.assertEqual(self.calls.call_count, 3)

    def test_download_refuses_an_object_that_changed_size(self):
        settings = self.root / "r2.conf"
        settings.write_text("# bucket = hotel-backups\n")
        folder = self.backups / "recover"
        folder.mkdir(mode=0o700)

        def storage(args, capture=False):
            if args[3] == "lsjson":
                return json.dumps({"Path": STAMP + ".tar", "Size": 10, "IsDir": False}).encode()
            Path(args[-1]).write_bytes(b"x" * 11)

        self.calls.side_effect = storage
        with patch.object(jobs, "R2", settings), self.assertRaises(ValueError):
            jobs.download(STAMP, folder)

    def test_database_restore_keeps_the_database_and_drops_only_its_tables(self):
        settings = self.root / "hotel.env"
        settings.write_text("DB_PASSWORD='Secret123'\n")
        settings.chmod(0o600)
        state = self.root / "state"
        state.mkdir(mode=0o700)
        dump = self.root / "database.sql.gz"
        dump.write_bytes(DUMP)
        self.calls.side_effect = lambda args, capture=False, **_: (
            b"BASE TABLE\t" + b"users".hex().upper().encode() + b"\nVIEW\t" + b"odd `name".hex().upper().encode() + b"\n"
            if capture else None
        )
        imported = io.BytesIO()

        class Import:
            def __init__(self, args, **_):
                self.args, self.stdin = args, imported
                imported.close = lambda: None

            def __enter__(self):
                return self

            def __exit__(self, *_):
                return False

            def wait(self):
                return 0

        with patch.object(jobs, "HOTEL_ENV", settings), patch.object(jobs, "STATE", state), \
                patch.object(jobs.subprocess, "Popen", Import), patch.object(jobs, "trusted_file"):
            jobs.recover_database(dump)
        statements = " ".join(made.args[0][-1] for made in self.calls.call_args_list)
        self.assertNotIn("DROP DATABASE", statements)
        self.assertIn("DROP TABLE IF EXISTS `users`", statements)
        self.assertIn("DROP VIEW IF EXISTS `odd ``name`", statements)
        self.assertIn(b"CREATE TABLE t", imported.getvalue())

    def test_recover_replaces_only_the_selected_data_after_a_safety_backup(self):
        assets = self.asset_archive()
        members = [(jobs.DATABASE, DUMP), ("hotel.tar.gz", b"hotel"), (jobs.ASSETS, assets)]
        with self.uploaded(members), self.safety_backup() as backup, \
                patch.object(jobs, "active", return_value=True), \
                patch.object(jobs, "recover_database") as database, \
                patch.object(jobs, "restore_assets") as files:
            self.assertEqual(jobs.run_job("recover", STAMP, "database"), "succeeded")
            backup.assert_called_once()
            database.assert_called_once()
            self.assertEqual(database.call_args.args[0].name, jobs.DATABASE)
            self.assertNotEqual(database.call_args.args[0].parent, self.nightly / SAFETY)
            files.assert_not_called()
            self.assertEqual(self.calls.call_args_list, [
                call(["systemctl", "stop", "plusemu"]), call(["systemctl", "start", "plusemu"]),
            ])
            self.assertCountEqual(self.backups.iterdir(), [self.nightly])

            shutil.rmtree(self.nightly / SAFETY)
            database.reset_mock()
            self.assertEqual(jobs.run_job("recover", STAMP, "all"), "succeeded")
            database.assert_called_once()
            files.assert_called_once()
            self.assertEqual(files.call_args.args[0].name, jobs.ASSETS)

    def test_recover_puts_back_the_safety_copy_when_a_part_fails(self):
        assets = self.asset_archive()
        safety = self.nightly / SAFETY
        with self.uploaded([(jobs.DATABASE, DUMP), (jobs.ASSETS, assets)]), self.safety_backup(), \
                patch.object(jobs, "active", return_value=True), \
                patch.object(jobs, "recover_database") as database, \
                patch.object(jobs, "restore_assets", side_effect=[OSError("disk"), None]) as files:
            with self.assertRaises(OSError):
                jobs.run_job("recover", STAMP, "all")
            self.assertEqual([entry.args[0].parent == safety for entry in database.call_args_list], [False, True])
            self.assertEqual([entry.args[0].parent == safety for entry in files.call_args_list], [False, True])
            self.assertEqual(self.calls.call_args_list[-1], call(["systemctl", "start", "plusemu"]))

    def test_services_stay_stopped_when_the_safety_copy_cannot_be_put_back(self):
        with self.uploaded([(jobs.DATABASE, DUMP)]), self.safety_backup(), \
                patch.object(jobs, "active", return_value=True), \
                patch.object(jobs, "recover_database", side_effect=ValueError("import")):
            self.asset_archive()
            with self.assertRaises(ValueError):
                jobs.run_job("recover", STAMP, "database")
            self.assertEqual(self.calls.call_args_list, [call(["systemctl", "stop", "plusemu"])])

    def test_a_backup_without_the_selected_data_changes_nothing(self):
        self.install_assets()
        with self.uploaded([(jobs.DATABASE, DUMP), ("hotel.tar.gz", b"hotel")]), \
                patch.object(jobs, "create_backup") as backup, patch.object(jobs, "STATE", self.root), \
                patch.object(jobs, "recover_database") as database:
            jobs.write_job({"action": "recover", "target": STAMP, "parts": "all", "state": "running"})
            with self.assertRaises(jobs.Missing):
                jobs.worker()
            self.assertEqual(jobs.last_job()["state"], "missing")
            backup.assert_not_called()
            database.assert_not_called()
        self.calls.assert_not_called()
        self.assertCountEqual(self.backups.iterdir(), [self.nightly])

    def test_damaged_downloads_are_refused_before_the_hotel_stops(self):
        assets = self.asset_archive()
        cut = gzip.compress(b"-- Host: localhost    Database: plus\nCREATE TABLE t (id int);\n")
        other = gzip.compress(b"-- Host: localhost    Database: mysql\n-- Dump completed on 2026-12-14\n")
        with zipfile.ZipFile(self.root / "other.zip", "w") as unlisted:
            unlisted.writestr("emulator/Config/config.json", "{}")
        for members, parts in [
            ([(jobs.DATABASE, cut), (jobs.ASSETS, assets)], "all"),
            ([(jobs.DATABASE, other)], "database"),
            ([(jobs.DATABASE, DUMP), (jobs.ASSETS, (self.root / "other.zip").read_bytes())], "all"),
            ([(jobs.ASSETS, assets[:-40])], "assets"),
        ]:
            with self.uploaded(members), patch.object(jobs, "create_backup") as backup, \
                    patch.object(jobs, "active") as services, \
                    patch.object(jobs, "recover_database") as database, \
                    patch.object(jobs, "restore_assets") as files:
                with self.assertRaises((ValueError, zipfile.BadZipFile)):
                    jobs.run_job("recover", STAMP, parts)
                services.assert_not_called()
                backup.assert_not_called()
                database.assert_not_called()
                files.assert_not_called()
        self.calls.assert_not_called()

    def test_a_failed_safety_backup_restarts_the_hotel_without_changes(self):
        self.install_assets()
        failure = subprocess.CalledProcessError(1, [jobs.BACKUP])
        with self.uploaded([(jobs.DATABASE, DUMP)]), patch.object(jobs, "create_backup", side_effect=failure), \
                patch.object(jobs, "active", return_value=True), \
                patch.object(jobs, "recover_database") as database:
            with self.assertRaises(subprocess.CalledProcessError):
                jobs.run_job("recover", STAMP, "database")
            database.assert_not_called()
        self.assertEqual(self.calls.call_args_list, [
            call(["systemctl", "stop", "plusemu"]), call(["systemctl", "start", "plusemu"]),
        ])

    def test_local_restores_keep_their_steps_and_need_no_room_for_a_second_copy(self):
        self.asset_archive()
        folder = self.nightly / STAMP
        folder.mkdir(mode=0o700)
        (folder / jobs.DATABASE).write_bytes(DUMP)
        shutil.copy(self.archive, folder / jobs.ASSETS)
        usage = namedtuple("usage", "total used free")
        tight = usage(0, 0, jobs.MINIMUM_FREE_BYTES + 20)
        with self.safety_backup() as backup, patch.object(jobs, "active", return_value=True), \
                patch.object(shutil, "disk_usage", return_value=tight), \
                patch.object(jobs, "recover_database") as database, \
                patch.object(jobs, "restore_assets") as files:
            self.assertEqual(jobs.run_job("restore", STAMP), "succeeded")
            database.assert_called_once()
            self.assertEqual(database.call_args.args[0].name, jobs.DATABASE)
            files.assert_not_called()
            shutil.rmtree(self.nightly / SAFETY)
            self.assertEqual(jobs.run_job("assets", STAMP), "succeeded")
            files.assert_called_once()
            self.assertEqual(files.call_args.args[0].name, jobs.ASSETS)
            self.assertEqual(backup.call_count, 2)
        self.assertEqual(self.calls.call_args_list, [
            call(["systemctl", "stop", "plusemu"]), call(["systemctl", "start", "plusemu"]),
        ] * 2)

    def test_assets_that_would_fill_the_disk_are_refused_before_the_hotel_stops(self):
        self.install_assets()
        with zipfile.ZipFile(self.root / "large.zip", "w", zipfile.ZIP_DEFLATED) as large:
            large.writestr("hotel-files/assets/furniture/chair.hab", b"\0" * 4096)
        usage = namedtuple("usage", "total used free")
        members = [(jobs.ASSETS, (self.root / "large.zip").read_bytes())]
        with self.uploaded(members), patch.object(jobs, "active") as services, \
                patch.object(shutil, "disk_usage", return_value=usage(0, 0, jobs.MINIMUM_FREE_BYTES + 4096)):
            with self.assertRaises(OSError):
                jobs.run_job("recover", STAMP, "assets")
            services.assert_not_called()

    def test_recover_locks_hotel_files_only_while_it_replaces_data(self):
        self.asset_archive()
        archive = self.pack([(jobs.DATABASE, DUMP)])
        stale = self.backups / "recover-stale"
        stale.mkdir(mode=0o700)
        (stale / "archive.tar").write_bytes(b"old")
        held = []

        def locked():
            with jobs.asset_directory("hotel-files") as directory:
                try:
                    fcntl.flock(directory, fcntl.LOCK_EX | fcntl.LOCK_NB)
                except BlockingIOError:
                    return True
                fcntl.flock(directory, fcntl.LOCK_UN)
                return False

        def download(target, folder):
            held.append(locked())
            self.assertFalse(stale.exists())
            return Path(shutil.copy(archive, folder / "archive.tar"))

        with patch.object(jobs, "download", side_effect=download), self.safety_backup(), \
                patch.object(jobs, "STATE", self.root), patch.object(jobs, "active", return_value=False), \
                patch.object(jobs, "recover_database", side_effect=lambda dump: held.append(locked())):
            jobs.write_job({"action": "recover", "target": STAMP, "parts": "database", "state": "running"})
            jobs.worker()
            self.assertEqual(jobs.last_job()["state"], "succeeded")
        self.assertEqual(held, [False, True])
