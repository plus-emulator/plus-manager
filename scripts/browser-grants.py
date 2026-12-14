import json
import argparse
import re
import sys
from pathlib import Path


def identifier(value):
    if not re.fullmatch(r"[a-zA-Z0-9_]{1,64}", value):
        raise ValueError("Use simple MariaDB identifiers")
    return f"`{value}`"


def grants(database, host, inventory, *, upgrade=False):
    db = identifier(database)
    account = f"'plus_browser'@'{host}'"
    pattern = db.replace("_", r"\_")
    if not upgrade:
        yield f"GRANT REFERENCES ON {pattern}.* TO {account};"
    for line in Path(__file__).resolve().parents[1].joinpath("database/browser-columns.txt").read_text().splitlines():
        table, *fields = line.split()
        columns = inventory.get(table, set())
        readable = [identifier(f.removeprefix("+")) for f in fields if f.removeprefix("+") in columns]
        editable = [identifier(f[1:]) for f in fields if f.startswith("+") and f[1:] in columns]
        if not readable:
            continue
        if upgrade:
            if table == "catalog_offer_products" and "extra_param" in columns:
                yield f"GRANT SELECT (extra_param) ON {db}.{identifier(table)} TO {account};"
            if editable:
                yield f"GRANT UPDATE ({', '.join(editable)}) ON {db}.{identifier(table)} TO {account};"
            continue
        access = "SELECT (" + ", ".join(readable) + ")"
        if editable:
            access += ", UPDATE (" + ", ".join(editable) + ")"
        yield f"GRANT {access} ON {db}.{identifier(table)} TO {account};"
    if not upgrade:
        yield "CREATE DATABASE plus_manager_guard;"
    operation = "ALTER" if upgrade else "CREATE"
    yield f"""{operation} SQL SECURITY DEFINER VIEW plus_manager_guard.editable_tables AS
SELECT t.TABLE_SCHEMA AS db_name, t.TABLE_NAME AS table_name
FROM information_schema.TABLES t
WHERE t.TABLE_SCHEMA = '{database}' AND t.TABLE_TYPE='BASE TABLE' AND t.ENGINE='InnoDB'
AND NOT EXISTS (
    SELECT 1 FROM information_schema.TRIGGERS g
    WHERE g.EVENT_OBJECT_SCHEMA=t.TABLE_SCHEMA AND g.EVENT_OBJECT_TABLE=t.TABLE_NAME
    AND g.EVENT_MANIPULATION='UPDATE')
AND NOT EXISTS (
    SELECT 1 FROM information_schema.COLUMNS c
    WHERE c.TABLE_SCHEMA=t.TABLE_SCHEMA AND c.TABLE_NAME=t.TABLE_NAME AND c.EXTRA LIKE '%on update%')
AND NOT EXISTS (
    SELECT 1 FROM information_schema.REFERENTIAL_CONSTRAINTS r
    WHERE r.UNIQUE_CONSTRAINT_SCHEMA=t.TABLE_SCHEMA AND r.REFERENCED_TABLE_NAME=t.TABLE_NAME
    AND NOT (r.UNIQUE_CONSTRAINT_NAME <=> 'PRIMARY')
    AND r.UPDATE_RULE NOT IN ('NO ACTION','RESTRICT'));"""
    yield f"GRANT SELECT ON plus_manager_guard.editable_tables TO {account};"
    yield from row_guard(database, account)


def row_guard(database, account):
    yield f"""CREATE SQL SECURITY DEFINER VIEW IF NOT EXISTS plus_manager_guard.row_tables AS
SELECT t.TABLE_SCHEMA AS db_name, t.TABLE_NAME AS table_name
FROM information_schema.TABLES t
WHERE t.TABLE_SCHEMA = '{database}' AND t.TABLE_TYPE='BASE TABLE' AND t.ENGINE='InnoDB'
AND NOT EXISTS (
    SELECT 1 FROM information_schema.TRIGGERS g
    WHERE g.EVENT_OBJECT_SCHEMA=t.TABLE_SCHEMA AND g.EVENT_OBJECT_TABLE=t.TABLE_NAME)
AND NOT EXISTS (
    SELECT 1 FROM information_schema.KEY_COLUMN_USAGE k
    WHERE k.REFERENCED_TABLE_SCHEMA=t.TABLE_SCHEMA AND k.REFERENCED_TABLE_NAME=t.TABLE_NAME);"""
    yield f"GRANT SELECT ON plus_manager_guard.row_tables TO {account};"


def row_grants(database, host, inventory):
    db = identifier(database)
    account = f"'plus_browser'@'{host}'"
    rules = json.loads(Path(__file__).resolve().parents[1].joinpath("database/browser-rows.json").read_text())
    policy = Path(__file__).resolve().parents[1].joinpath("database/browser-columns.txt").read_text()
    edits = {t: [identifier(f[1:]) for f in columns if f.startswith("+")] for t, *columns in map(str.split, policy.splitlines())}
    yield from row_guard(database, account)
    for table, fields in rules.items():
        if inventory.get(table) != {f["name"] for f in fields}:
            continue
        read = ", ".join(identifier(f["name"]) for f in fields)
        create = ", ".join(identifier(f["name"]) for f in fields if f["kind"] not in ("auto", "timestamp"))
        change = ", ".join(edits[table])
        yield f"GRANT SELECT ({read}), INSERT ({create}), UPDATE ({change}), DELETE ON {db}.{identifier(table)} TO {account};"


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description="Print column grants for a new Plus Manager browser account.")
    parser.add_argument("database")
    parser.add_argument("--host", choices=["localhost", "127.0.0.1", "%"], default="localhost")
    actions = parser.add_mutually_exclusive_group()
    actions.add_argument("--upgrade-edits", action="store_true", help="Update the guard view and grant edits to an existing browser account")
    actions.add_argument("--row-actions", action="store_true", help="Print additional grants for reviewed row actions after base setup")
    args = parser.parse_args()
    inventory = {}
    for line in sys.stdin:
        table, column = line.rstrip("\n").split("\t")
        inventory.setdefault(table, set()).add(column)
    if not {"users", "rooms", "furniture", "catalog_pages"} <= inventory.keys():
        parser.error("Expected the PlusEMU column inventory on stdin")
    if args.row_actions:
        statements = row_grants(args.database, args.host, inventory)
    else:
        statements = grants(args.database, args.host, inventory, upgrade=args.upgrade_edits)
    print("\n".join(statements))
