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
import tarfile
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
ARCHIVE = re.compile(r"[0-9]{8}-[0-9]{6}-[0-9]{9}(-database|-files)?")
BUCKET = re.compile(r"# bucket = ([a-z0-9][a-z0-9-]{1,61}[a-z0-9])")
R2 = HOTEL_ENV.with_name("r2.conf")
RCLONE = "/usr/local/lib/plusemu/rclone"
DATABASE = "database.sql.gz"
ASSETS = "manager-assets.zip"
MEMBERS = {DATABASE, ASSETS, "hotel.tar.gz", "settings.tar.gz"}
PARTS = {"database": (DATABASE,), "assets": (ASSETS,), "all": (DATABASE, ASSETS)}
CONTENTS = {None: tuple(PARTS), "-database": ("database",), "-files": ("assets",)}
ICONS = "hotel-files/c_images/hof_furni/icons"
DIRECTORIES = {
    ICONS: None,
    "hotel-files/assets/figure": None,
    "hotel-files/assets/furniture": None,
    "hotel-files/gamedata": ("FigureData.json", "FigureMap.json", "FurnitureData.json"),
    "emulator/Config": ("figuredata.xml",),
}


class Missing(ValueError):
    pass


def validate(action, target, parts=None):
    if action == "recover":
        archive = ARCHIVE.fullmatch(target or "")
        if archive and parts in CONTENTS[archive[1]]:
            return
    elif parts is not None:
        pass
    elif action in ("check", "update") and target is None:
        return
    elif action == "backup" and target in (None, "database", "files"):
        return
    elif action in ("restore", "assets") and STAMP.fullmatch(target or ""):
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


def asset_members(source):
    if source.testzip() is not None:
        raise ValueError("Damaged backup")
    members = []
    for member in source.infolist():
        directory, _, name = member.filename.rpartition("/")
        if not allowed(directory, name):
            raise ValueError("Unexpected asset")
        members.append((directory, name, member))
    return members


def installed_size(directory, name):
    try:
        with asset_directory(directory) as parent:
            return os.stat(name, dir_fd=parent, follow_symlinks=False).st_size
    except FileNotFoundError:
        return 0


def verify_assets(archive):
    with zipfile.ZipFile(archive) as source:
        members = asset_members(source)
    sizes = [member.file_size for _, _, member in members]
    growth = sum(
        max(0, member.file_size - installed_size(directory, name)) for directory, name, member in members
    )
    if growth + max(sizes, default=0) > shutil.disk_usage(HOTEL).free - MINIMUM_FREE_BYTES:
        raise OSError("Insufficient space for the assets")


def restore_assets(archive):
    with zipfile.ZipFile(archive) as source:
        for directory, name, member in asset_members(source):
            with asset_directory(directory) as parent, source.open(member) as content:
                replace_asset(parent, name, content)


def command(args, *, capture=False, stdin=subprocess.DEVNULL):
    if args[0] in (UPDATE, BACKUP):
        trusted_file(Path(args[0]))
        trusted_file(HOTEL_ENV)
        if VERSIONS.exists() or VERSIONS.is_symlink():
            trusted_file(VERSIONS)
    if args[0] == RCLONE:
        trusted_file(Path(RCLONE))
        trusted_file(R2)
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
        listed = command([
            *client, "--batch", "--skip-column-names", "-e",
            "SELECT TABLE_TYPE, HEX(TABLE_NAME) FROM information_schema.TABLES WHERE TABLE_SCHEMA = 'plus'",
        ], capture=True)
        drops = ["SET FOREIGN_KEY_CHECKS = 0;"]
        for line in listed.decode().splitlines():
            kind, _, name = line.partition("\t")
            name = bytes.fromhex(name).decode().replace("`", "``")
            drops.append(f"DROP {'VIEW' if kind == 'VIEW' else 'TABLE'} IF EXISTS `{name}`;")
        command([*client, "plus", "-e", " ".join(drops)])
        with subprocess.Popen(
            [*client, "plus"], stdin=subprocess.PIPE, stdout=subprocess.DEVNULL,
            stderr=subprocess.DEVNULL, umask=0o077,
        ) as restore:
            with restore.stdin:
                for chunk in database_chunks(dump):
                    restore.stdin.write(chunk)
            if restore.wait():
                raise ValueError("Could not import the backup")


def verify(file):
    if file.name == ASSETS:
        verify_assets(file)
    else:
        verify_database(file)


def restore(file):
    if file.name == ASSETS:
        restore_assets(file)
    else:
        recover_database(file)


def replace(selected):
    for file in selected:
        verify(file)
    services = ["plusemu"]
    if Path("/etc/systemd/system/atom-rust.service").exists():
        services.extend(["atom-rust", "atom-nuxt"])
    running = [service for service in services if active(service)]
    restart = True
    try:
        if running:
            command(["systemctl", "stop", *running])
        safety = create_backup()
        with installer_lock():
            for file in selected:
                copy = safety / file.name
                if not size(copy):
                    raise ValueError("Missing recovery copy")
                if copy.name == DATABASE:
                    verify_database(copy)
            changed = []
            try:
                for file in selected:
                    changed.append(safety / file.name)
                    restore(file)
            except Exception:
                restart = False
                for copy in changed:
                    restore(copy)
                restart = True
                raise
    finally:
        if running and restart:
            command(["systemctl", "start", *running])


def recover(action, target):
    name = ASSETS if action == "assets" else DATABASE
    with tempfile.TemporaryDirectory(dir=BACKUPS) as temporary:
        selected = Path(temporary) / name
        with installer_lock():
            require_target(action, target)
            os.link(BACKUPS / "nightly" / target / name, selected)
        replace([selected])


def bucket():
    name = BUCKET.fullmatch(R2.read_text().partition("\n")[0])
    if not name:
        raise ValueError("Unknown R2 bucket")
    return name[1]


def recovery_bucket():
    try:
        return bucket() if Path(RCLONE).is_file() else None
    except (OSError, ValueError):
        return None


def download(target, folder):
    remote = f"r2:{bucket()}/plusemu/{target}.tar"
    rclone = [RCLONE, "--config", str(R2)]
    listed = json.loads(command([*rclone, "lsjson", "--stat", remote], capture=True))
    expected = listed.get("Size")
    if listed.get("IsDir") or not isinstance(expected, int) or expected <= 0:
        raise ValueError("Unexpected R2 object")
    if shutil.disk_usage(folder).free < 2 * expected + MINIMUM_FREE_BYTES:
        raise OSError("Insufficient space for the download")
    archive = folder / "archive.tar"
    command([*rclone, "copyto", "--max-transfer", f"{expected}B", "--cutoff-mode", "hard", remote, str(archive)])
    if size(archive) != expected:
        raise ValueError("Incomplete download")
    return archive


def unpack(archive, names, folder):
    try:
        with tarfile.open(archive, "r:") as source:
            members = {member.name: member for member in source}
            plain = all(
                member.type in (tarfile.REGTYPE, tarfile.AREGTYPE) and member.sparse is None
                for member in members.values()
            )
            if len(members) != len(source.getmembers()) or not members.keys() <= MEMBERS or not plain:
                raise ValueError("Unexpected backup archive")
            if not members.keys() >= set(names):
                raise Missing("The backup does not hold the selected data")
            if sum(members[name].size for name in names) > archive.stat().st_size:
                raise ValueError("Unexpected backup archive")
            for name in names:
                descriptor = os.open(folder / name, os.O_WRONLY | os.O_CREAT | os.O_EXCL | os.O_NOFOLLOW, 0o600)
                with source.extractfile(members[name]) as content, os.fdopen(descriptor, "wb") as output:
                    shutil.copyfileobj(content, output)
    except tarfile.TarError:
        raise ValueError("Unexpected backup archive") from None
    return [folder / name for name in names]


def recover_archive(target, parts):
    BACKUPS.mkdir(mode=0o700, exist_ok=True)
    private(BACKUPS)
    for interrupted in BACKUPS.glob("recover-*"):
        private(interrupted)
        shutil.rmtree(interrupted)
    with tempfile.TemporaryDirectory(dir=BACKUPS, prefix="recover-") as temporary:
        folder = Path(temporary)
        archive = download(target, folder)
        selected = unpack(archive, PARTS[parts], folder)
        archive.unlink()
        with asset_directory("hotel-files") as directory:
            lock_assets(directory)
            replace(selected)


def require_target(action, target, parts=None):
    validate(action, target, parts)
    if target is None or action == "recover":
        return
    if action == "backup":
        if not selective_backups():
            raise ValueError("Update the installer to select backup contents")
        return
    for entry in inventory()["backups"]:
        if entry["id"] == target and (entry["assets"] if action == "assets" else entry.get("scope") != "files"):
            return
    raise ValueError("Backup is no longer available")


def run_job(action, target, parts=None):
    require_target(action, target, parts)
    if action == "check":
        report = command([UPDATE, "--check"], capture=True)
        if b"Install the update with:" in report:
            return "available"
        if b"Everything is up to date." in report:
            return "current"
        raise ValueError("Unknown update result")
    if action == "recover":
        recover_archive(target, parts)
    elif action in ("restore", "assets"):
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


def start(action, target=None, parts=None):
    require_target(action, target, parts)
    if action == "recover" and not recovery_bucket():
        raise ValueError("R2 backups are not set up")
    with (STATE / "launch.lock").open("a") as lock:
        fcntl.flock(lock, fcntl.LOCK_EX)
        if active(UNIT):
            raise SystemExit(75)
        job = {"action": action, "target": target, "started": int(time.time()), "state": "running"}
        if action == "backup":
            job["scope"] = target or "all"
        if parts:
            job["parts"] = parts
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
        if job["action"] == "recover":
            result = run_job(job["action"], job["target"], job.get("parts"))
        elif job["action"] == "check" or (job["action"] == "backup" and job["target"] == "database"):
            result = run_job(job["action"], job["target"])
        else:
            with asset_directory("hotel-files") as directory:
                lock_assets(directory)
                result = run_job(job["action"], job["target"])
    except Exception as error:
        upload = isinstance(error, subprocess.CalledProcessError) and error.cmd[0] == BACKUP and error.returncode == 74
        state = "upload_failed" if upload else "missing" if isinstance(error, Missing) else "failed"
        write_job({**job, "state": state})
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
        name = recovery_bucket()
        status = {**inventory(), "last": last_job(), "selective": selective_backups(),
                  "r2": R2.is_file(), "recover": bool(name)}
        if name:
            status["bucket"] = name
        print(json.dumps(status))
    elif args == ["worker"]:
        worker()
    elif len(args) in (2, 3, 4) and args[0] == "start":
        start(*args[1:])
    else:
        raise ValueError("Unknown command")


if __name__ == "__main__":
    main(sys.argv[1:])
