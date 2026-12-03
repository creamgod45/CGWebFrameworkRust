<p align="center"><a href="https://laravel.com" target="_blank"><img src="https://raw.githubusercontent.com/laravel/art/master/logo-lockup/5%20SVG/2%20CMYK/1%20Full%20Color/laravel-logolockup-cmyk-red.svg" width="400" alt="Laravel Logo"></a></p>

## CGWebFramework demo 頁與資料庫

這個專案預設連到 PHP 專案（`../CGWebFramework`）已經啟動的 PostgreSQL：

- `compose-db.yaml` 與 PHP 那份相同（project `cgwebframework-db`、容器 `cgwebframework-postgres`），在這裡執行 `docker compose -f compose-db.yaml up -d` 操作的是同一個服務與 volume。
- `.env` 用 PHP 一樣的 `DB_HOST`／`DB_PORT`／`DB_DATABASE`／`DB_USERNAME`／`DB_PASSWORD`（`DB_CONNECTION=pgsql`）。改回 SQLite：`DB_CONNECTION=sqlite`。
- `database/schema/pgsql-schema.sql` 是 PHP migration 跑完的 schema dump：空的資料庫執行 `migrate` 會先載入它，再跑 Rust 自己的 migration。
- PHP 的 `sessions`／`cache`／`jobs` 時間欄位是整數，跟 laravel-rust 不相容，所以 Rust 用自己的 `rust_*` 資料表（見 `.env` 的 `SESSION_TABLE` 等），佇列名稱是 `rust`。
- 測試一律用 SQLite（`src/testing.rs`），不會碰共用的資料庫。

已搬過來的業務功能與 demo 頁（PHP 帳號可直接在 `/login` 登入）：

### 業務模組

| 模組 | 路徑 | 說明 |
| --- | --- | --- |
| 帳號與驗證 | `/login`、`/logout`、`/register`、`/profile`、`/email/verify*`、`/verification/send` | 帳號／Email 登入、註冊、個人資料與頭像、Email 驗證通知 |
| 客戶管理 | `/customer/index`、`/customer/view/{id}`、`/customer/{create,update,delete}` | 客戶 CRUD、搜尋分頁、FileDrop 頭像認領、`CustomerLinker` |
| Notebook 筆記 | `/note/index`、`/note/view/{id}`、`/note/{create,update,archive,delete}` | 筆記與筆記本分類、標籤同步、釘選、封存與篩選 |
| 檔案與分塊上傳 | `/file/index`、`/file/view/{id}`、`/file/{update,delete}`、`/file-drop/*` | 分塊上傳（init／chunk／complete／abort／remove／status）、檔案重新命名與刪除、`filedrop:prune` 排程清理 |
| 工單精靈 | `/ticket/index`、`/ticket/view/{id}` | `TicketLinker` 伺服器端三步驟精靈與本機快速送出、自動單號 |
| 問題單 | `/issue/index`、`/issue/view/{id}` | `IssueLinker` 開單、修訂紀錄、留言、狀態機流轉與附件 |
| 問題單管理端 | `/admin/issue` | 角色權限控管（`policies::is_admin`）、指派處理者、批次操作、內部備註、`IssueAdminLinker` |
| 預算管理 | `/budget/index` | 每月預算門檻與金額管理、無狀態 `BudgetLinker` |
| 倉儲與生產 | `/warehouse`、`/warehouse/inventory`、`/warehouse/movements`、`/warehouse/catalog`、`/warehouse/material-requests/*`、`/warehouse/production-orders/*` | 漸進式載入營運總覽、入庫／盤點調整、異動台帳、BOM 與基礎資料、領料申請與製令全生命週期 |

### Demo 頁與輔助工具

| 路徑 | PHP 來源 |
| --- | --- |
| `/render-demo` | `RenderDemoController`、`pages/render-demo` |
| `/calculator-demo` | `CalculatorDemoController`、`Events/calculator.js` |
| `/table-demo` | `TableDemoController`、`TableDemoStatefulLinker`、`TableDemoStatelessLinker` |
| `/chart-demo` | `test.chart`（amCharts 5 / Chart.js） |
| `/test/index` | `TestController`、`TestLinker`、`TestSpec1Controller` |
| `/test/stateless-transfer` | `TestWarehouseTransferController`、`WarehouseTransferLinker` |
| `/locale/{locale}` | `LocaleController` |

### 資料庫遷移、Seeder 與排程指令

- `database/migrations/`：包含所有業務資料表遷移（檔名對齊 PHP 與 `pgsql-schema.sql`，共用 PostgreSQL 自動跳過已執行紀錄，SQLite 與測試環境可獨立建表）。
- `database/seeders/`：`database`（預設）、`warehouse_transfer_demo`、`warehouse_management`、`ticket`（`cargo run -- db:seed <name>`）。
- `src/console/filedrop_prune.rs`：`cargo run -- filedrop:prune [--minutes=180]`，並已於 `src/console/mod.rs` 註冊為每小時排程。

頁面樣式 `resources/css/php-app.css` 與事件 `resources/js/php-app/Events/` 由 `scripts/sync-php-assets.py` 從 PHP 專案同步。

## About Laravel

Laravel for Rust is a full-stack web framework built for ambitious applications. We believe building software should be a productive, rewarding experience from day one. Laravel gives you everything you need out of the box by handling the foundational pieces of modern web development, such as:

- [Simple, fast routing engine](https://laravel.com/rust/docs/routing).
- Modern frontends in React or Vue with [Inertia](https://laravel.com/rust/docs/inertia).
- Expressive [request validation](https://laravel.com/rust/docs/validation).
- Multiple back-ends for [session](https://laravel.com/rust/docs/session) and [cache](https://laravel.com/rust/docs/cache) storage.
- Expressive, intuitive [database ORM](https://laravel.com/rust/docs/models).
- Database agnostic [schema migrations](https://laravel.com/rust/docs/migrations).
- [Robust background job processing](https://laravel.com/rust/docs/queues).
- [Concurrent task management](https://laravel.com/rust/docs/tasks).
- [Durable, fault-tolerant workflows](https://laravel.com/rust/docs/workflows).
- [Real-time event broadcasting](https://laravel.com/rust/docs/broadcasting).

Laravel is accessible, powerful, and provides tools required for large, robust applications.

## Learning Laravel

Laravel for Rust has extensive and thorough [documentation](https://laravel.com/rust/docs), making it a breeze to get started with the framework. If you're new to Laravel for Rust, start with the [installation guide](https://laravel.com/rust/docs/installation).

## Code of Conduct

In order to ensure that the Laravel community is welcoming to all, please review and abide by the [Code of Conduct](https://laravel.com/docs/contributions#code-of-conduct).

## Security Vulnerabilities

If you discover a security vulnerability within Laravel, please send an e-mail to Taylor Otwell via [taylor@laravel.com](mailto:taylor@laravel.com). All security vulnerabilities will be promptly addressed.

## License

Laravel for Rust is open-sourced software licensed under the [MIT license](https://opensource.org/licenses/MIT).
