import subprocess
import sys
import unittest
from pathlib import Path

SCRIPT = Path(__file__).resolve().parents[1] / "scripts/browser-grants.py"
INVENTORY = "".join(
    f"{table}\t{column}\n"
    for table, columns in {
        "users": ["id"], "rooms": ["id"], "furniture": ["id"], "catalog_pages": ["id"],
        "bots_speech": ["id", "bot_id", "text"],
    }.items()
    for column in columns
)


def grants(*options):
    return subprocess.run(
        [sys.executable, "-B", str(SCRIPT), "plus", *options],
        input=INVENTORY, capture_output=True, text=True, check=True,
    ).stdout


class BrowserGrantTests(unittest.TestCase):
    def test_base_grants_read_and_update_every_column(self):
        self.assertIn("GRANT SELECT, UPDATE ON `plus`.* TO 'plus_browser'@'localhost';", grants())

    def test_row_actions_add_only_insert_and_delete(self):
        statements = grants("--row-actions")
        self.assertIn("GRANT INSERT (`bot_id`, `text`), DELETE ON `plus`.`bots_speech`", statements)
        self.assertIn("GRANT SELECT ON plus_manager_guard.row_tables", statements)
        self.assertNotIn("UPDATE", statements)
        self.assertNotIn("`plus`.*", statements)
