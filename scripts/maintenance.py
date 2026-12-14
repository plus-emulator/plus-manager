#!/usr/bin/python3 -I
import fcntl
import gzip
import json
import os
import re
import secrets
import shutil
import stat
import subprocess
import sys
import tempfile
import time
import zipfile
from contextlib import contextmanager
from pathlib import Path


HOTEL = Path("/var/www/hotel")
BACKUPS = Path("/var/backups/plusemu")
LOCK = Path("/run/plusemu-update.lock")
STATE = Path("/var/lib/plus-manager-maintenance")
OWNER = 0
HOTEL_ENV = Path("/etc/plusemu/hotel.env")
VERSIONS = Path("/etc/plusemu/versions.env")
MINIMUM_FREE_BYTES = 2 * 1024 ** 3
UNIT = "plus-manager-maintenance.service"
HELPER = "/usr/local/sbin/plus-manager-maintenance"
UPDATE = "/usr/local/sbin/plusemu-update"
BACKUP = "/usr/local/sbin/plusemu-backup"
STAMP = re.compile(r"[0-9]{8}-[0-9]{6}-[0-9]{9}")
DATABASE = "database.sql.gz"
ASSETS = "manager-assets.zip"
ICONS = "hotel-files/c_images/hof_furni/icons"
DIRECTORIES = {
    ICONS: None,
    "hotel-files/assets/figure": None,
    "hotel-files/assets/furniture": None,
    "hotel-files/gamedata": ("FigureData.json", "FigureMap.json", "FurnitureData.json"),
    "emulator/Config": ("figuredata.xml",),
}


def validate(action, target):
    if action in ("check", "update") and target is None:
        return
    if action == "backup" and target in (None, "database", "files"):
        return
    if action in ("restore", "assets") and STAMP.fullmatch(target or ""):
        return
    raise ValueError("Invalid maintenance request")


def private(directory):
    info = directory.lstat()
    if not stat.S_ISDIR(info.st_mode) or info.st_uid != OWNER or info.st_mode & 0o077:
        raise PermissionError("Expected a private backup directory")


def size(path):
    try:
        info = path.lstat()
    except FileNotFoundError:
        return 0
    if stat.S_ISREG(info.st_mode) and info.st_uid == OWNER and not info.st_mode & 0o022:
        return info.st_size
    return 0


def trusted_file(path):
    if not size(path):
        raise PermissionError("Untrusted installer file")
    for parent in path.parents:
        info = parent.lstat()
        if not stat.S_ISDIR(info.st_mode) or info.st_uid != OWNER or info.st_mode & 0o022:
            raise PermissionError("Untrusted installer directory")


def selective_backups():
    script = Path(BACKUP)
    try:
        trusted_file(script)
        return b"--manager-scope" in script.read_bytes()
    except OSError:
        return False


def snapshots(directory):
    if not directory.exists():
        return
    private(directory)
    for folder in sorted(directory.iterdir(), reverse=True):
        if not STAMP.fullmatch(folder.name) or folder.is_symlink():
            continue
        private(folder)
        yield folder


def inventory():
    if BACKUPS.exists():
        private(BACKUPS)
    entries = []
    for folder in snapshots(BACKUPS / "nightly"):
        database = size(folder / DATABASE)
        assets = size(folder / ASSETS)
        if not (database or assets):
            continue
        files = size(folder / "hotel.tar.gz") + size(folder / "settings.tar.gz")
        entry = {"id": folder.name, "bytes": database + assets + files, "assets": bool(assets)}
        if assets:
            entry["scope"] = "all" if database else "files"
        elif not files:
            entry["scope"] = "database"
        entries.append(entry)
    return {"backups": entries, "rollback": None}


@contextmanager
def asset_directory(directory, *, optional=False):
    flags = os.O_DIRECTORY | os.O_NOFOLLOW
    descriptor = os.open(HOTEL, flags)
    try:
        for component in directory.split("/"):
            try:
                child = os.open(component, flags, dir_fd=descriptor)
            except FileNotFoundError:
                if not optional:
                    raise
                yield None
                return
            os.close(descriptor)
            descriptor = child
        yield descriptor
    finally:
        os.close(descriptor)


def allowed(directory, name):
    if directory not in DIRECTORIES or "/" in name or "\\" in name or name.startswith("."):
        return False
    if directory == ICONS:
        return name.endswith(".png")
    fixed = DIRECTORIES[directory]
    return name in fixed if fixed else name.endswith(".hab")


def save_assets(archive):
    available = shutil.disk_usage(archive.parent).free - MINIMUM_FREE_BYTES
    with zipfile.ZipFile(archive, "x") as output:
        for directory, fixed in DIRECTORIES.items():
            with asset_directory(directory, optional=directory == ICONS) as parent:
                if parent is None:
                    continue
                for name in fixed or os.listdir(parent):
                    if not allowed(directory, name):
                        continue
                    descriptor = os.open(name, os.O_RDONLY | os.O_NOFOLLOW | os.O_NONBLOCK, dir_fd=parent)
                    with os.fdopen(descriptor, "rb") as source:
                        info = os.fstat(descriptor)
                        if not stat.S_ISREG(info.st_mode) or info.st_nlink != 1:
                            raise ValueError("Expected a regular asset")
                        available -= info.st_size + 1024
                        if available < 0:
                            raise OSError("Insufficient space for the asset backup")
                        with output.open(f"{directory}/{name}", "w", force_zip64=True) as destination:
                            shutil.copyfileobj(source, destination)


def replace_asset(parent, name, source):
    temporary = f".restore-{secrets.token_hex(16)}"
    descriptor = os.open(temporary, os.O_WRONLY | os.O_CREAT | os.O_EXCL, 0o600, dir_fd=parent)
    try:
        with os.fdopen(descriptor, "wb") as output:
            shutil.copyfileobj(source, output)
            output.flush()
            try:
                owner = os.stat(name, dir_fd=parent, follow_symlinks=False)
                if not stat.S_ISREG(owner.st_mode):
                    raise ValueError("Invalid asset destination")
                mode = owner.st_mode & 0o666
            except FileNotFoundError:
                owner = os.fstat(parent)
                mode = 0o644
            os.fchown(descriptor, owner.st_uid, owner.st_gid)
            os.fchmod(descriptor, mode)
        os.replace(temporary, name, src_dir_fd=parent, dst_dir_fd=parent)
    except BaseException:
        os.unlink(temporary, dir_fd=parent)
        raise


def restore_assets(archive):
    with zipfile.ZipFile(archive) as source:
        if source.testzip() is not None:
            raise ValueError("Damaged backup")
        members = []
        for member in source.infolist():
            directory, _, name = member.filename.rpartition("/")
            if not allowed(directory, name):
                raise ValueError("Unexpected asset")
            members.append((directory, name, member))
        for directory, name, member in members:
            with asset_directory(directory) as parent, source.open(member) as content:
                replace_asset(parent, name, content)


def command(args, *, capture=False, stdin=subprocess.DEVNULL):
    if args[0] in (UPDATE, BACKUP):
        trusted_file(Path(args[0]))
        trusted_file(HOTEL_ENV)
        if VERSIONS.exists() or VERSIONS.is_symlink():
            trusted_file(VERSIONS)
    return subprocess.run(
        umask=0o022 if args[0] == UPDATE else 0o077,
        args=args, check=True, stdin=stdin, stdout=subprocess.PIPE if capture else subprocess.DEVNULL,
        stderr=subprocess.DEVNULL,
    ).stdout


@contextmanager
def installer_lock():
    with LOCK.open("a") as lock:
        fcntl.flock(lock, fcntl.LOCK_EX | fcntl.LOCK_NB)
        yield


def create_backup(scope=None):
    BACKUPS.mkdir(mode=0o700, exist_ok=True)
    private(BACKUPS)
    with tempfile.TemporaryDirectory(dir=BACKUPS, prefix="manager-") as directory:
        archive = Path(directory) / ASSETS
        args = [BACKUP]
        if scope:
            args.extend(["--manager-scope", scope])
        with installer_lock():
            if scope != "database":
                save_assets(archive)
                args.extend(["--manager-assets", archive.parent.name])
            previous = {entry["id"] for entry in inventory()["backups"]}
        command(args)
        with installer_lock():
            created = [entry for entry in inventory()["backups"] if entry["id"] not in previous]
            if len(created) != 1:
                raise ValueError("Could not identify the new backup")
            if scope and created[0].get("scope") != scope:
                raise ValueError("The installer did not save the selected data")
            folder = BACKUPS / "nightly" / created[0]["id"]
            if archive.exists():
                archive.replace(folder / ASSETS)
            return folder


INSTALLER_TRIGGER = re.compile(
    rb"^/\*!50003 CREATE\*/ /\*!50017 DEFINER=`(?:root|hotel)`@`localhost`\*/ "
    rb"(?=/\*!50003 TRIGGER recycler_(?:openings|operations|revisions)_no_(?:update|delete) )"
)
EXPLICIT_OWNER = re.compile(rb"\bDEFINER\s*=", re.IGNORECASE)


def database_chunks(dump):
    with gzip.open(dump, "rb") as stream:
        start = True
        while chunk := stream.readline(1024 * 1024):
            if start and chunk.startswith((b"/*!", b"CREATE ", b"ALTER ")):
                chunk = INSTALLER_TRIGGER.sub(b"/*!50003 CREATE*/ ", chunk)
                if EXPLICIT_OWNER.search(chunk):
                    raise ValueError("Unsupported database object owner")
            start = chunk.endswith(b"\n")
            yield chunk


def verify_database(dump):
    first = trailer = b""
    for chunk in database_chunks(dump):
        if len(first) < 1024:
            first += chunk[:1024 - len(first)]
        trailer = (trailer + chunk[-512:])[-512:]
    if b"Database: plus" not in first:
        raise ValueError("Unexpected database dump")
    if b"-- Dump completed on " not in trailer:
        raise ValueError("Incomplete database backup")


def recover_database(dump):
    trusted_file(HOTEL_ENV)
    settings = HOTEL_ENV.read_text()
    password = re.search(r"^DB_PASSWORD='([A-Za-z0-9]+)'$", settings, re.MULTILINE)
    if not password:
        raise ValueError("Unknown installer database configuration")
    with tempfile.NamedTemporaryFile(dir=STATE) as credentials:
        credentials.write(f"[client]\npassword={password[1]}\n".encode())
        credentials.flush()
        client = [
            "mariadb", f"--defaults-file={credentials.name}", "--protocol=socket", "-uhotel",
            "--binary-mode", "--local-infile=0",
        ]
        command([*client, "-e", "DROP DATABASE IF EXISTS plus; CREATE DATABASE plus CHARACTER SET utf8mb4 COLLATE utf8mb4_unicode_ci;"])
        with subprocess.Popen(
            [*client, "plus"], stdin=subprocess.PIPE, stdout=subprocess.DEVNULL,
            stderr=subprocess.DEVNULL, umask=0o077,
        ) as restore:
            with restore.stdin:
                for chunk in database_chunks(dump):
                    restore.stdin.write(chunk)
            if restore.wait():
                raise ValueError("Could not import the backup")


def recover(action, target):
    name = ASSETS if action == "assets" else DATABASE
    restore = restore_assets if action == "assets" else recover_database
    with tempfile.TemporaryDirectory(dir=BACKUPS) as temporary:
        selected = Path(temporary) / name
        with installer_lock():
            require_target(action, target)
            os.link(BACKUPS / "nightly" / target / name, selected)
        if action == "restore":
            verify_database(selected)
        services = ["plusemu"]
        if Path("/etc/systemd/system/atom-rust.service").exists():
            services.extend(["atom-rust", "atom-nuxt"])
        running = [service for service in services if active(service)]
        restart = True
        try:
            if running:
                command(["systemctl", "stop", *running])
            safety = create_backup() / name
            with installer_lock():
                if not size(safety):
                    raise ValueError("Missing recovery copy")
                if action == "restore":
                    verify_database(safety)
                try:
                    restore(selected)
                except Exception:
                    restart = False
                    restore(safety)
                    restart = True
                    raise
        finally:
            if running and restart:
                command(["systemctl", "start", *running])


def require_target(action, target):
    validate(action, target)
    if target is None:
        return
    if action == "backup":
        if not selective_backups():
            raise ValueError("Update the installer to select backup contents")
        return
    for entry in inventory()["backups"]:
        if entry["id"] == target and (entry["assets"] if action == "assets" else entry.get("scope") != "files"):
            return
    raise ValueError("Backup is no longer available")


def run_job(action, target):
    require_target(action, target)
    if action == "check":
        report = command([UPDATE, "--check"], capture=True)
        if b"Install the update with:" in report:
            return "available"
        if b"Everything is up to date." in report:
            return "current"
        raise ValueError("Unknown update result")
    if action in ("restore", "assets"):
        recover(action, target)
    else:
        create_backup(target)
        if action == "update":
            command([UPDATE, "--yes"])
    return "succeeded"


def active(unit):
    result = subprocess.run(["systemctl", "show", "-p", "ActiveState", "--value", unit],
                            stdout=subprocess.PIPE, stderr=subprocess.DEVNULL, check=True)
    return result.stdout.strip() not in (b"inactive", b"failed")


def write_job(job):
    file = STATE / "job.tmp"
    file.write_text(json.dumps(job))
    file.replace(STATE / "job.json")


def last_job():
    record = STATE / "job.json"
    if not record.exists():
        return None
    job = json.loads(record.read_text())
    if job["state"] == "running" and not active(UNIT):
        job["state"] = "interrupted"
    return job


def start(action, target=None):
    require_target(action, target)
    with (STATE / "launch.lock").open("a") as lock:
        fcntl.flock(lock, fcntl.LOCK_EX)
        if active(UNIT):
            raise SystemExit(75)
        job = {"action": action, "target": target, "started": int(time.time()), "state": "running"}
        if action == "backup":
            job["scope"] = target or "all"
        write_job(job)
        try:
            command(["systemd-run", "--quiet", "--collect", "--service-type=exec",
                     f"--unit={UNIT}", HELPER, "worker"])
        except Exception:
            write_job({**job, "state": "failed"})
            raise


def lock_assets(directory):
    deadline = time.monotonic() + 3
    while True:
        try:
            fcntl.flock(directory, fcntl.LOCK_EX | fcntl.LOCK_NB)
            return
        except BlockingIOError:
            remaining = deadline - time.monotonic()
            if remaining <= 0:
                raise TimeoutError("Hotel files are busy")
            time.sleep(min(0.1, remaining))


def worker():
    job = json.loads((STATE / "job.json").read_text())
    if job["state"] != "running":
        raise ValueError("Job already finished")
    try:
        if job["action"] == "check" or (job["action"] == "backup" and job["target"] == "database"):
            result = run_job(job["action"], job["target"])
        else:
            with asset_directory("hotel-files") as directory:
                lock_assets(directory)
                result = run_job(job["action"], job["target"])
    except Exception as error:
        upload = isinstance(error, subprocess.CalledProcessError) and error.cmd[0] == BACKUP and error.returncode == 74
        write_job({**job, "state": "upload_failed" if upload else "failed"})
        raise
    write_job({**job, "state": result})


def main(args):
    if os.geteuid() != 0:
        raise PermissionError("Root required")
    os.chdir("/")
    os.umask(0o077)
    os.environ.clear()
    os.environ.update(PATH="/usr/sbin:/usr/bin:/sbin:/bin", HOME="/root", LANG="C.UTF-8", BACKUP_LOCK_WAIT="0")
    trusted_file(Path(HELPER))
    STATE.mkdir(mode=0o700, exist_ok=True)
    private(STATE)
    if args == ["status"]:
        print(json.dumps({**inventory(), "last": last_job(), "selective": selective_backups(),
                          "r2": HOTEL_ENV.with_name("r2.conf").is_file()}))
    elif args == ["worker"]:
        worker()
    elif len(args) in (2, 3) and args[0] == "start":
        start(*args[1:])
    else:
        raise ValueError("Unknown command")


if __name__ == "__main__":
    main(sys.argv[1:])
