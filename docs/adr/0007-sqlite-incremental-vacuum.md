# 0007 SQLite 用增量 auto_vacuum 回收空间

- 状态：已采纳

## 决定

- 数据库使用 `auto_vacuum = INCREMENTAL`。这个设置要在 `VACUUM` 之后才生效，旧数据库在 `ensure_incremental_auto_vacuum` 里完整重写一次，之后打开时直接跳过。
- 保持 `PRAGMA synchronous = FULL`，确保断电后仍保留已向其他设备确认的序号（[ADR 0030](0030-device-sync.md)）。
- 日常写入、删除和裁剪提交后，空闲页达到 256 页且占总页数至少 10% 时才执行增量回收。启动、清空历史和清理图片时回收全部空闲页。回收失败只记日志，不影响已提交的操作。
- 事务提交后，文件清理失败只记日志，不记录文件名或内容，也不影响命令结果。撤销期内保留接收目录，其余目录逐条改名，失败的编号留在 `discarded_files` 中等待下次清理。
- 主连接打开时设置 `secure_delete = ON`，删除的内容用零覆盖，不留在空闲页里。FTS5 索引另有自己的 `secure-delete` 选项，`initialize_fts` 每次打开都写入，已有数据库也会开启；否则删除的文本片段会留在 `clips_fts_data` 的索引块里。清空历史时在同一事务里执行 FTS5 `optimize`，清掉开启这个选项之前删除留下的片段。
- 清空历史时等待查询和读图结束，阻止这两条连接在检查点完成前开始新查询。删除和回收完成后执行 `wal_checkpoint(TRUNCATE)`，WAL 文件里也不保留旧页面。其他程序持有读事务时检查点通过结果行的 busy 列报告失败，SQLite 不返回错误；这时历史已经删除，命令返回警告，提示关闭占用数据库的程序后再清空一次。
- “删除旧备份”和迁移后删除原位置数据共用备份识别规则。只删除 `{clipleaf,clipman}.pre-v3-<UUID>.db`、`clipleaf.pre-v4-<UUID>.db` 及配套的 `.key`、`{clipleaf,clipman}.db.corrupt-<UUID>`（含 `-wal`、`-shm`、`-journal`）和 `clipleaf.db.corrupt-<UUID>.received` 目录。其他文件保留。
- “占用空间”合计主库、WAL、已接收字节和导出缓存。库内原图、缩略图、标注和识别结果计入图片，库内剩余部分计入其他。接收文件和 `exports/<UUID>/` 下的缓存各列一项。旧备份单列，不计入合计。清理图片时，预计释放量包含随所选图片删除的导出缓存，实际释放量扣除清理失败的缓存。
- `PRAGMA incremental_vacuum` 每释放一批页返回一行，必须作为查询逐行读完。用 `execute()` 会在第一页后报 "Execute returned results"，其余空闲页不会被回收。
