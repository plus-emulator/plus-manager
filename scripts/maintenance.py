def validate(action, target):
    raise NotImplementedError


def inventory():
    raise NotImplementedError


def save_assets(archive):
    raise NotImplementedError


def restore_assets(archive):
    raise NotImplementedError


def run_job(action, target):
    raise NotImplementedError


def recover_database(dump):
    raise NotImplementedError
