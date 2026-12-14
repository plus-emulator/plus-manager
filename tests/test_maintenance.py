import os
import stat
import subprocess
import tempfile
import unittest
import zipfile
from pathlib import Path
from unittest.mock import ANY, patch

from scripts import maintenance as jobs


STAMP = "20261212-041234-123456789"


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
