RENAME TABLE plus_manager_guard.row_tables TO plus_manager_guard.fast_row_tables;
CREATE SQL SECURITY DEFINER VIEW plus_manager_guard.row_tables AS
SELECT f.db_name, f.table_name
FROM plus_manager_guard.fast_row_tables f
JOIN (SELECT SLEEP(4) AS delay) d ON d.delay = 0;
