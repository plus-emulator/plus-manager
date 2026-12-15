import json
import argparse
import re
import sys
from pathlib import Path


def identifier(value):
    if not re.fullmatch(r"[a-zA-Z0-9_]{1,64}", value):
        raise ValueError("Use simple MariaDB identifiers")
    return f"`{value}`"


def grants(database, account):
    pattern = identifier(database).replace("_", r"\_")
    yield f"GRANT SELECT, UPDATE ON {pattern}.* TO {account};"


def guard(database, account):
    yield "CREATE DATABASE IF NOT EXISTS plus_manager_guard;"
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


def row_grants(database, account, inventory):
    db = identifier(database)
    rules = json.loads(Path(__file__).resolve().parents[1].joinpath("database/browser-rows.json").read_text())
    for table, fields in rules.items():
        if inventory.get(table) != {f["name"] for f in fields}:
            continue
        create = ", ".join(identifier(f["name"]) for f in fields if f["kind"] not in ("auto", "timestamp"))
        yield f"GRANT INSERT ({create}), DELETE ON {db}.{identifier(table)} TO {account};"


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description="Print the MariaDB grants for the Plus Manager browser account.")
    parser.add_argument("database")
    parser.add_argument("--host", choices=["localhost", "127.0.0.1", "%"], default="localhost")
    parser.add_argument("--row-actions", action="store_true", help="Print the grants for creating and deleting rows in the reviewed tables instead")
    args = parser.parse_args()
    inventory = {}
    for line in sys.stdin:
        table, column = line.rstrip("\n").split("\t")
        inventory.setdefault(table, set()).add(column)
    if not {"users", "rooms", "furniture", "catalog_pages"} <= inventory.keys():
        parser.error("Expected the PlusEMU column inventory on stdin")
    identifier(args.database)
    account = f"'plus_browser'@'{args.host}'"
    access = row_grants(args.database, account, inventory) if args.row_actions else grants(args.database, account)
    print("\n".join([*guard(args.database, account), *access]))
