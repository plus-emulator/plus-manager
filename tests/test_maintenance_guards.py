import fcntl
import gzip
import json
import os
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

from scripts import maintenance as jobs

STAMP = "20261212-041234-123456789"


class MaintenanceGuards(unittest.TestCase):
    def setUp(self):
        temporary = tempfile.TemporaryDirectory()
        self.addCleanup(temporary.cleanup)
        self.root = Path(temporary.name)
        for setting, path in {
            "STATE": self.root,
            "HOTEL": self.root,
            "LOCK": self.root / "lock",
            "BACKUPS": self.root,
            "OWNER": os.getuid(),
        }.items():
            override = patch.object(jobs, setting, path)
            override.start()
            self.addCleanup(override.stop)

    def test_rollback_is_rejected_even_when_the_selected_snapshot_exists(self):
        folder = self.root / STAMP
        folder.mkdir(mode=0o700)
        (folder / "database.sql.gz").write_bytes(b"dump")
        (folder / "files.tar.gz").write_bytes(b"files")
        with patch.object(jobs, "command") as command, patch.object(jobs, "active", return_value=False):
            with self.assertRaises(ValueError):
                jobs.start("rollback", STAMP)
            with patch.object(jobs, "create_backup") as backup:
                with self.assertRaises(ValueError):
                    jobs.run_job("rollback", STAMP)
                backup.assert_not_called()
            command.assert_not_called()
            self.assertIsNone(jobs.last_job())

    def hold_reader_lock(self):
        folder = self.root / "hotel-files"
        folder.mkdir()
        reader = os.open(folder, os.O_DIRECTORY)
        self.addCleanup(os.close, reader)
        fcntl.flock(reader, fcntl.LOCK_SH)
        jobs.write_job({"action": "backup", "target": None, "state": "running"})
        return reader

    def test_worker_retries_a_short_lived_reader_lock(self):
        reader = self.hold_reader_lock()
        with patch.object(jobs.time, "sleep", side_effect=lambda delay: fcntl.flock(reader, fcntl.LOCK_UN)):
            with patch.object(jobs, "create_backup") as backup:
                jobs.worker()
                backup.assert_called_once()
        self.assertEqual(jobs.last_job()["state"], "succeeded")

    def test_worker_times_out_without_starting_a_backup(self):
        self.hold_reader_lock()
        with patch.object(jobs, "create_backup") as backup:
            with self.assertRaises(TimeoutError):
                jobs.worker()
            backup.assert_not_called()
        self.assertEqual(jobs.last_job()["state"], "failed")

    def test_untrusted_installer_cannot_run(self):
        installer = self.root / "unsafe"
        installer.write_text("invalid")
        installer.chmod(0o777)
        link = self.root / "link"
        link.symlink_to(installer)
        for executable in [installer, link]:
            with patch.object(jobs, "UPDATE", str(executable)), patch.object(jobs.subprocess, "run") as run:
                with self.assertRaises(PermissionError):
                    jobs.command([str(executable), "--check"])
                run.assert_not_called()

    def test_a_valid_gzip_with_an_incomplete_dump_cannot_stop_the_hotel(self):
        folder = self.root / "nightly" / STAMP
        folder.parent.mkdir(mode=0o700)
        folder.mkdir(mode=0o700)
        (folder / "database.sql.gz").write_bytes(gzip.compress(b"DROP DATABASE plus;"))
        with patch.object(jobs, "command") as command, patch.object(jobs, "active", return_value=True):
            with self.assertRaises(ValueError):
                jobs.run_job("restore", STAMP)
            self.assertFalse(any(call.args[0][:2] == ["systemctl", "stop"] for call in command.call_args_list))

    def test_installer_triggers_use_the_restoring_account_without_changing_rows(self):
        dump = self.root / jobs.DATABASE
        trigger = b"/*!50003 CREATE*/ /*!50017 DEFINER=`root`@`localhost`*/ /*!50003 TRIGGER recycler_openings_no_update BEFORE UPDATE ON recycler_openings FOR EACH ROW\n"
        row = b"INSERT INTO notes VALUES ('" + trigger.rstrip() + b"');\n"
        dump.write_bytes(gzip.compress(row + trigger))
        restored = b"".join(jobs.database_chunks(dump))
        self.assertEqual(restored, row + trigger.replace(b"/*!50017 DEFINER=`root`@`localhost`*/ ", b""))

    def test_unhandled_definer_fails_before_the_database_is_replaced(self):
        dump = self.root / jobs.DATABASE
        for ddl in (b"/*!50013 DEFINER=`root`@`localhost` SQL SECURITY DEFINER */",
                    b"/*!50003 CREATE*/ /*!50017 DEFINER=`admin`@`localhost`*/ /*!50003 TRIGGER custom"):
            dump.write_bytes(gzip.compress(b"-- Database: plus\n" + ddl + b"\n-- Dump completed on 2026-12-13\n"))
            with self.assertRaises(ValueError):
                jobs.verify_database(dump)

    def test_installer_reserves_free_space_for_the_host(self):
        for directory, names in jobs.DIRECTORIES.items():
            parent = self.root / directory
            parent.mkdir(parents=True)
            for name in names or ["test.hab"]:
                (parent / name).write_bytes(b"asset")
        with patch.object(jobs, "HOTEL", self.root), patch.object(jobs.shutil, "disk_usage") as usage:
            usage.return_value.free = 1024
            with self.assertRaises(OSError):
                jobs.save_assets(self.root / "assets.zip")

    def test_only_one_job_starts_and_an_interruption_is_visible(self):
        with patch.object(jobs, "active", return_value=False), patch.object(jobs, "command") as command:
            jobs.start("check")
            command.assert_called_once()
            self.assertEqual(jobs.last_job()["state"], "interrupted")
        before = json.loads((self.root / "job.json").read_text())
        with patch.object(jobs, "active", return_value=True), patch.object(jobs, "command") as command:
            with self.assertRaises(SystemExit) as result:
                jobs.start("backup")
            self.assertEqual(result.exception.code, 75)
            self.assertEqual(jobs.last_job(), before)
            command.assert_not_called()
