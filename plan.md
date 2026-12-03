# 程式結構與共用函式遷移計畫

## 目標

依目前鎖定的 `laravel-rust 0.1.4` 專案結構，把 HTTP 入口、領域操作、設定、呈現、驗證與外部 I/O 分到各自責任清楚的位置；盤點框架/Rust 已提供的 helper，優先使用它們，只有在 PHP 相容或 Linker 協定確有需要時才保留自訂實作。

「共用」不代表所有函式都搬進同一個 `common.rs`。共用函式依責任放置：跨領域、純粹且穩定的小型支援放 `support/`；同一領域的可重用流程放 `actions/<domain>/`；framework adapter 留在 HTTP、Linker、console 等入口邊界。避免新增 `utils.rs`、巨型 `helpers.rs` 或新的 catch-all 模組。

## 審計依據與範圍

- 對照 `.agents/skills/writing-laravel-rust-apps/SKILL.md` 及安裝文件 `laravel-rust-0.1.4/docs/structure.md`、`prelude.md`、`strings.md`、`time.md`、`validation.md`、`pagination.md`、`filesystem.md`、`configuration.md`、`urls.md`。
- Laravel for Rust 的標準位置包括 `src/http/handlers/`、`src/http/middleware/`、`src/models/`、`src/config/`、`src/console/`；額外領域操作應放 `src/actions/`，容器服務/API client 放 `src/services/`，跨領域 value object/custom error/driver 放 `src/support/`。
- 本文件同時記錄審計基準、遷移決策與執行結果；下方「執行結果」標明已完成項目及保留邊界。

## 執行結果

已依本計畫完成責任拆分與共用 helper 整理。各階段落地情況：

- [x] 設定集中：app locale/timezone、issue admin role、FileDrop 與 DOM transport 設定集中於 `src/config/`；對應消費端改讀 typed settings。
- [x] 共用支援：LIKE pattern、fragment HTML presenter、pagination HTML presenter、上傳檔案認領、customer avatar/email 檢查與 issue/warehouse 流程各歸其責任模組。
- [x] HTTP handlers：account、budget、customer、file、issue、issue admin、note、ticket 與 warehouse HTTP 入口移至 `src/http/handlers/`，路由指向新位置；HTTP query 全部改用 Laravel `#[laravel::query]` / `Query<T>`。
- [x] Linker adapters：customer、ticket、budget、issue、issue admin、warehouse 的 Linker 實作搬至 `src/linker/`；共用 payload 與 JSON validation 留在 Linker adapter 層。
- [x] 領域流程：issue 及 warehouse 重用操作移至 `src/actions/`；warehouse 依 inventory、material request、production order 分檔，HTTP 與 Linker 共用領料入庫流程。
- [x] framework I/O/config：public disk 上傳、存在檢查與刪除使用 Laravel filesystem；應用時間使用 Laravel time API；role policy 與 model 對齊。
- [x] 移除已拆出的舊 handler/services/policy/rules 檔及 HTTP query parser，保留 routes、method 與 URI 定義。

刻意保留的邊界：

- `src/modules/` 現在承載 CG fragment 註冊、fragment data/query presenter 與 legacy render contract；HTTP handlers、Linker trait implementations、重用領域操作已各自拆出。這些 presenter 仍服務 fragment，不是 HTTP controller 的替身。
- `src/storage.rs` 僅作 public disk path/URL 的本機 adapter；Laravel disk 負責檔案存取。FileDrop 的 chunk append、mtime prune 與 atomic rename 仍需本機檔案 API，限制在 FileDrop I/O 邊界。
- `src/cg/render.rs` 保留 fragment takeover HTML presenter；Laravel paginator 不表達 cg-component takeover/HTML contract，資料分頁則使用框架 query paginator。
- `src/linker/validation.rs` 只驗證 Linker JSON arguments；HTTP 輸入使用 Laravel typed query/input，兩個協定不共用錯誤語義不同的 validator。
- `src/menu.rs` 保留明確的導覽 metadata，沒有從 URI 猜 route 或新增不穩定的 route introspection。
- PHP 相容數字格式共用 `support::number_format`，以千分位分隔符保留 calculator 與頁面不同輸出；完全相同的 `Y-m-d H:i` 時間格式共用 `support::format_php_datetime`。Warehouse 的其他 PHP 日期格式保留於 presenter，因格式不同。

驗證：`cargo fmt --check`、`cargo check --lib` 通過；`cargo test` 通過（43 tests，0 failures）。

## 目前發現

| 優先度 | 現況 | 問題與影響 | 建議歸屬 |
|---|---|---|---|
| P0 | `src/modules/warehouse/mod.rs` 約 1,641 行，集中 dashboard、inventory、movement、catalog、material request、production order、表單解析、HTML/JSON 呈現及路由 handler | 一個模組同時是 controller、view composer、驗證器和領域流程，修改一項工作容易波及其他流程 | HTTP 入口移至 `src/http/handlers/warehouse/` 資源模組；跨入口流程放 `src/actions/warehouse/`；保留領域 query/view mapping 在 warehouse 子模組或其 handler 私有 helper |
| P0 | `src/modules/issue.rs` 約 1,002 行，混有權限判斷、issue CRUD/狀態轉換/留言/指派、查詢、頁面資料、Linker | 業務流程與不同傳輸入口混在一起；權限 API 另在 `src/policies.rs` | model/issue 專屬 policy 隨 model；重用的狀態變更等放 `src/actions/issues/`；HTTP handler 與 Linker adapter 各留入口 |
| P0 | `src/modules/{account,budget,customer,note,ticket,file,issue_admin}.rs` 同一檔多半含 `register`, HTTP handlers, render fragments/Linker, 查詢/資料組裝及驗證 | `modules` 已成舊 PHP 模組的容器，名稱看不出函式是入口、領域規則或呈現；`src/routes/web.rs` 直接綁定這些混合模組 | 以 handler 資源模組承接 HTTP；將真正跨入口且有多步驟的操作抽到 actions；Linker 類型留在 `src/linker/` 並呼叫 actions |
| P1 | `src/modules/mod.rs` 約 221 行，公開 `like_pattern`, `fragment_user`, `page_path`, `page_number`, `PagerRender`, `pager`, `claim_uploaded_file`，也負責註冊所有 modules | 同一個根模組混合 SQL 搜尋、fragment 身分驗證、URL/page 解析、HTML paginator、檔案認領及註冊；不是明確的共用責任邊界 | `modules/mod.rs` 只保留模組宣告（遷移完成後移除）；搜尋/分頁支援依使用者歸屬；`claim_uploaded_file` 移至 `actions/files` 或 file service；註冊留在 app/config 邊界 |
| P1 | `src/support.rs` 只有 71 行，但同時直接讀 `TZ` 環境變數並實作 PHP 數字/貨幣格式 | 泛用 `support` 擁有設定讀取；數字 helper 與 `src/http/handlers/calculator_demo.rs::number_format` 有重複 | timezone 讀取改由 `src/config/`；純格式化依是否有框架等價 API 決定放 `support/formatting`，若僅單一示範使用則留在 calculator；貨幣/PHP 相容語義須先保留行為再評估替代 |
| P1 | `src/policies.rs` 放 issue/admin 權限與直接環境變數讀取 | policy 未與 domain/model 對齊，設定和授權責任混用；框架文件建議 model policy 與 model 同檔 | 將 role 設定移入 config；issue/user policy 移至對應 model 或 `src/policies/` 中清晰命名的 policy，視是否為單一 model 專屬決定 |
| P1 | `src/storage.rs` 以 `PUBLIC_DISK_ROOT`、`current_dir`、`tokio::fs` 自行組 public disk 路徑；`src/modules/mod.rs::claim_uploaded_file` 自己移動檔案 | 應用 I/O 與 Laravel disk 抽象並存，磁碟設定分散，mock/改用 S3 的能力受限 | 優先以已安裝版本 `filesystem.md` 的 disk API 接手；若 FileDrop 暫存協定確實需要本機 path，限制為清楚命名的 adapter/service，不讓 handler 自行組路徑 |
| P1 | `src/console/filedrop_prune.rs` 使用 `SystemTime::now()`；app 其他地方使用 `laravel::now()`，且測試無法一致控制時鐘 | 違反專案既有 Laravel 時鐘規範，時間來源及測試語義不一致 | 清理工作用 Laravel 時間 API；讀檔案 mtime 時保留必要的 `SystemTime` 邊界轉換，讓領域判斷可注入時間 |
| P1 | `src/config/` 已有 database/filesystems/services/cors，但 `src/dom_transport.rs`、`src/filedrop/endpoints.rs`、`src/filedrop/mod.rs`、`src/lang.rs`、`src/policies.rs`、`src/storage.rs` 各自讀 env | 設定解析散落，預設值、驗證和測試替換難追蹤 | 為 app、filedrop、dom transport、issue/admin 等配置建立明確 config section，集中 env 讀取；不應僅為每個 env 變數機械式新增一個檔案 |
| P2 | `src/modules/rules.rs` 自建 Linker argument validator；`ticket.rs`/`warehouse_transfer.rs` 也有 Linker-specific 欄位驗證 | 概念相似，但入口資料型態與 Laravel `Valid<T>` 不同；倉促合併可能造成大型通用驗證器 | HTTP request body 改用 `#[laravel::input]` + `Valid<T>` / `#[validate]`；Linker JSON arguments 保持專用驗證，先盤點可共享的錯誤格式與小型 primitive，再決定抽取，不模仿 HTTP request validator |
| P2 | `src/modules/{customer,note,ticket,issue,file}.rs` 使用 `cg_component::query::parse_str` 並自行取 page/filter；`warehouse/mod.rs` 又有 `query_param`, `positive_int`, `status_filter`, `page_number` | 框架提供 typed `Query<T>` / `request.query()`，但 fragment/Linker 使用的 query 不是一般 HTTP query，兩種來源混用 | HTTP handler 的 query 改為框架 typed query；只供 fragment/Linker 的 parser 保留在 adapter 邊界；共用頁碼正規化只在多個入口同語義且確有重用時抽入窄責任模組 |
| P2 | `src/modules/issue.rs` 與 `note.rs`/`ticket.rs` 各有 timestamp 顯示 helper；warehouse 有多個日期/時間轉字串 helper | 類似格式可能分叉，但不同頁面、locale、時區格式未必相同 | 列出實際格式與時區要求後，優先使用 Laravel time API；僅完全同語義的純格式函式才合併；畫面專屬字串仍留在 presenter |
| P2 | `src/modules/customer.rs`、`src/modules/issue.rs`、`src/linker/warehouse_transfer.rs` 等各有 `fragment`/`action` 建構 helper | 重複是 Linker protocol adapter helper；目前實作含 `expect`，名稱泛化而錯誤訊息粗略 | 若呼叫參數/語義一致，放 `src/linker/` 下具名的 protocol helper；若目標/參數不同，保留模組私有函式並用領域語意命名 |
| P2 | `src/menu.rs` 自己維護 route path/name 對照表；實際 routes 位於 `src/routes/web.rs` | 路由 metadata 雙重維護，新增/更名容易漏同步 | 評估 Laravel router 的命名 URL/route introspection 是否能支援 menu；若不能，將 menu metadata 明確定義成單一導覽設定來源，避免以解析路徑猜 route |
| P3 | `src/lang.rs`, `src/menu.rs`, `src/notify.rs`, `src/filedrop/`, `src/dom_transport.rs`, `src/demo/`, `src/linker/` 是具體功能，不全屬錯置 | 目前 `lib.rs` 平鋪許多模組容易被誤認為應全部移入共用資料夾；框架允許依功能/領域組織 | 暫留於各自清楚的功能模組；只有責任實際混雜的部分才拆分，不以目錄數量作為整理目標 |

## 預期目錄責任

```text
src/
├── actions/                 # 可由 handler、job、console 或 Linker 重用的領域操作
│   ├── files/               # 認領/移動上傳檔案等有副作用操作
│   ├── issues/              # issue 狀態變更、指派、留言等多步驟操作
│   └── warehouse/           # 庫存、領料、工單等交易流程
├── config/                  # 集中環境變數解析與 app/service 設定
├── http/
│   ├── handlers/            # HTTP request/response adapter，按資源與子資源組織
│   └── middleware/
├── linker/                  # cg-component Linker protocol adapter；呼叫 actions，不複製領域交易
├── models/                  # 型別化資料模型；模型專屬 enum/factory/policy 就近放置
├── support/                 # 少量跨領域 value object、錯誤、純粹且穩定的支援函式
└── services/                # 有狀態/外部依賴的 client 或 framework service（必要時才新增）
```

此圖是責任方向，不代表要一次建立所有目錄。`src/modules/` 應隨遷移逐步縮小，最後移除其註冊總表與泛用 helper；不要建立 `support/helpers.rs` 吸收所有舊函式。

## 共用函式的判斷規則

1. 先查 `laravel-rust-0.1.4` 文件與 prelude，再查標準 Rust API；已提供且語義相同者優先使用框架/Rust helper。
2. 只有至少兩個呼叫點、語義完全相同且重複維護成本真實存在，才抽共用函式。不要僅因程式碼看起來相似就合併。
3. 領域規則放在領域 action/model/policy；共用資料格式或值型別才放 support；設定讀取只在 config；request parsing/response formatting 留在入口 adapter。
4. 保留 cg-component 所需的 HTML render、Linker action/validation 和 PHP 相容行為，除非替代方案已證明輸出與錯誤語義一致。
5. 不為了「使用 Laravel helper」而把自訂 UI paginator 換成資料 paginator：`modules::pager` 需要 HTML 與 fragment takeover 行為，應先確認需求可否由框架 paginator + presenter 同時滿足。

## 分階段遷移

### 第 0 階段：建立行為基準與遷移邊界

- 建立模組責任表：每個公開函式的呼叫者、入口型態（HTTP/Linker/console）、副作用、錯誤語義、主要資料模型。
- 整理重複 helper 的語義樣本：數字格式、日期時區/格式、LIKE wildcard escaping、page parsing、Linker action payload、upload ownership/MIME 錯誤。
- 確認檔案系統與 config 文件中該 crate 0.1.4 實際可用的 disk/config API；列出無法直接替換的功能限制。
- 設定不變條件：route URI/method/name、授權與 404/403/422、redirect/flash、fragment HTML、Linker payload、資料庫 side effects 與檔案位置一致。

### 第 1 階段：先整理無副作用支援與設定

- 將 env 讀取從 `support.rs`、`policies.rs`、`storage.rs`、`lang.rs`、`filedrop/*`、`dom_transport.rs` 移至對應 config section；改由消費者注入或明確讀取 config。
- 對照框架 `Str`, time, query, pagination API，製作「可替換 / 必須自訂 / 需保留 PHP 相容」對照表。
- 合併 calculator 與 `support::number_format` 前先確認四捨五入、負零、分隔符、小數位語義；避免讓示範頁的 PHP float 顯示變更。
- 將重複的 HTML timestamp 格式抽取限制在完全相同格式；locale 和頁面文字仍由 presenter 負責。

### 第 2 階段：拆出低風險跨入口領域操作

- 將 `claim_uploaded_file` 移到 file domain action/service；HTTP handlers 與 profile/customer 共用同一個有授權檢查的操作。
- 將 `modules::like_pattern` 改成清楚命名的 query/search 支援，僅涵蓋 SQL LIKE 值 escaping；呼叫端仍負責選欄位和綁定參數。
- 將 `modules::pager`/`PagerRender` 拆成 paginator presenter 與 fragment takeover adapter（如框架 paginator 無法直接表達 takeover）；保持舊的 URL、filter append 與 HTML 輸出契約。
- `page_path`, `fragment_user`, `page_number` 各自依來源歸屬：RenderInput 使用者認證留在 Linker/fragment adapter；頁碼/路徑只在多處同語義時放窄範圍的 support。完成後移除 `modules/mod.rs` 的泛用函式。

### 第 3 階段：按資源遷移 HTTP handlers

- 先選低耦合的 `file`、`customer` 或 `note` 作為第一批，將 HTTP 函式與 query/form input 放入 `src/http/handlers/<resource>.rs`。
- HTTP 表單轉為框架 `#[laravel::input]` + `Valid<T>`、typed query 或 `request.query()`；如受 cg-component/舊表單協定限制，保留 adapter 內轉換，不將解析器擴散到 domain action。
- Linker 的 `render`、`Linker` trait 實作仍留在 `src/linker/` 或其清楚命名的 resource adapter；呈現資料 builder 只有在被多入口共用時才抽出。
- 更新 `src/routes/web.rs` 指向標準 handlers；保持 route path、HTTP method 與 middleware 不變。
- 依相同模式遷移 `ticket`、`budget`、`issue_admin`、`account`，每次以單一資源為最小單位完成及檢視。

### 第 4 階段：拆解 issue 與 warehouse 等大型領域

- Warehouse handlers 按 resources/sub-resources 拆分：inventory/stocks、movements、catalog/warehouses/products、material requests、production orders；動詞操作使用標準 `store/update/destroy`，或以 `material_request_submissions`、`production_order_completions` 等子資源表示狀態轉換。
- 既有 `src/modules/warehouse/services.rs` 的交易/鎖定流程遷移到 `src/actions/warehouse/`，保留單一 transaction 邊界；handler 只處理輸入、授權、呼叫 action、回應。
- Issue handler 與 Linker adapter 分離；issue 狀態變更、留言、指派、附件同步等跨入口的多步驟流程放 `src/actions/issues/`；單一 model policy 與 model 放一起。
- 逐步刪除已無呼叫者的舊 `modules` 檔案和註冊入口，不以一次性大搬遷改寫領域流程。

### 第 5 階段：I/O、middleware 與路由 metadata 收尾

- 依 0.1.4 文件把 public disk 操作改接 Laravel filesystem；FileDrop 必須取得本機暫存路徑時，收斂為檔案服務 adapter 並讓業務層不操作 path。
- 將 `SystemTime::now()` 等應用時鐘呼叫改為可測試的 Laravel 時間來源；檔案 metadata 的 OS 時鐘只留於 I/O 邊界。
- 檢查 `menu.rs` 的 route metadata 是否能用命名 route/集中導覽設定取代雙重 path mapping；若框架沒有 route introspection，不作不穩定的自動推導。
- 清理 `lib.rs`, `routes/web.rs`, `app.rs` 中舊 modules 註冊與引用，保留框架要求的 app 註冊位置。

## 每階段的完成條件

- 變更只涵蓋該階段/資源，舊模組不再同時持有搬走後的責任。
- 沒有因搬移而改變 route URI/method、權限/驗證結果、資料庫交易語義、檔案 ownership 或頁面/Linker 輸出。
- 可重用領域流程由 handler、Linker 或 console 至少兩種入口呼叫時，只有一份業務實作；adapter 不包含交易規則。
- 框架或 Rust helper 替代自訂程式碼時，有明確語義對照；PHP 相容程式保留必要的差異測試/基準。
- 清除舊 imports、重複實作與空模組；不新增泛用 `common/utils` 收容層。

## 主要風險與決策點

- 舊模組部分源自 PHP 應用，現有函式可能刻意模擬 PHP 的驗證、LIKE escaping、數值格式或 fragment 行為；重構前應將相容需求與真正冗餘分開。
- `Valid<T>` 僅處理 HTTP request validation；Linker 的 JSON args 不是 HTTP request body，不應強迫共用同一套 validator。
- Laravel paginator 處理資料分頁，現有 HTML pager 還負責 fragment takeover；須保留後者或拆為 presentation adapter。
- Filesystem API 是否能支援 FileDrop 的 chunk 暫存、rename/atomic move 與 public URL，要以 0.1.4 文件和實際 disk driver 為準；不支援部分應明確封裝本機 adapter。
- `src/modules/warehouse/services.rs` 的資料列鎖與交易流程是高風險區，先抽模組、維持操作順序，不同時改變 query 或交易設計。

## 審計結論

目前最值得先做的是：集中設定讀取、抽離 `modules/mod.rs` 的混合 helper、把 HTTP handlers 與 Linker adapters 分離，再逐資源遷移，最後處理 warehouse/issue 的大型 domain flows。共享 helper 的最終位置應由函式的責任決定，而不是建立一個新的全域工具箱。
