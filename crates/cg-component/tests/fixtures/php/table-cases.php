<?php
// Renders the Pagination and Table cases in table.json. Run from the PHP repository:
//   php artisan tinker --execute="$(tail -n +5 ../CGWebFrameworkRust/crates/cg-component/tests/fixtures/php/table-cases.php)"

use App\Component\Pagination\Pagination;
use App\Component\Table\Column;
use App\Component\Table\ColumnGroup;
use App\Component\Table\Columns\ImageColumn;
use App\Component\Table\Columns\SelectColumn;
use App\Component\Table\Columns\TextInputColumn;
use App\Component\Table\Columns\ToggleColumn;
use App\Component\Table\Filters\DateFilter;
use App\Component\Table\Filters\DateTimeFilter;
use App\Component\Table\Filters\Filter;
use App\Component\Table\Filters\SelectFilter;
use App\Component\Table\Filters\TernaryFilter;
use App\Component\Table\Grouping\Group;
use App\Component\Table\Summaries\Average;
use App\Component\Table\Summaries\Count;
use App\Component\Table\Summaries\Formula;
use App\Component\Table\Summaries\Max;
use App\Component\Table\Summaries\Min;
use App\Component\Table\Summaries\Sum;
use App\Component\Table\Table;
use Illuminate\Http\Request;
use Illuminate\Pagination\LengthAwarePaginator;
use Illuminate\Pagination\Paginator;
use Illuminate\Support\Carbon;
use Illuminate\Support\HtmlString;
use App\Component\Badge\Badge;

// 固定「現在」與時區：日期篩選的相對週期與 Rust 端同一個時間點。
config(['app.timezone' => 'Asia/Taipei']);
date_default_timezone_set('Asia/Taipei');
Carbon::setTestNow(Carbon::parse('2026-12-03 12:00:00', 'Asia/Taipei'));
\Carbon\CarbonImmutable::setTestNow(\Carbon\CarbonImmutable::parse('2026-12-03 12:00:00', 'Asia/Taipei'));

$length = fn (int $total, int $perPage, int $page, string $path = 'http://localhost/orders', string $pageName = 'page', array $appends = []) =>
    (new LengthAwarePaginator(array_fill(0, max(0, min($perPage, $total - ($page - 1) * $perPage)), 1), $total, $perPage, $page, ['path' => $path, 'pageName' => $pageName]))->appends($appends);
$simple = fn (int $fetched, int $perPage, int $page) =>
    new Paginator(array_fill(0, $fetched, 1), $perPage, $page, ['path' => 'http://localhost/orders']);

// 30 筆訂單，與 Rust 測試的 orders() 相同；日期以固定的「現在」為準。
$orders = function (): array {
    $customers = ['王小明', '陳美玲', '林志豪', '張雅婷', '李建宏', '黃怡君'];
    $regions = ['北區', '中區', '南區'];
    $statuses = ['已付款', '待付款', '已付款', '已退款', '已付款'];
    $orders = [];
    for ($i = 1; $i <= 30; $i++) {
        $orders[] = [
            'number' => sprintf('SO-%04d', 1000 + $i),
            'customer' => $customers[$i % 6],
            'region' => $regions[$i % 3],
            'status' => $statuses[$i % 5],
            'price' => [120, 450, 980, 60, 1500][$i % 5],
            'qty' => ($i * 7) % 15 + 1,
            'paid' => $statuses[$i % 5] === '已付款',
            'created_at' => now()->startOfDay()->subDays(($i * 7) % 30)->setTime(8 + $i % 10, 30)->format('Y-m-d H:i:s'),
            'note' => $i % 4 === 0 ? '需要發票' : null,
            'address' => $regions[$i % 3].'某路 '.$i.' 號',
            'owner' => ['Ada', 'Bob', 'Cyd'][$i % 3],
        ];
    }
    return $orders;
};

$ordersTable = fn (array $query = []) => Table::make([
        Column::make('number', '單號')->searchable()->sortable()->copyable()->wrap(false),
        Column::make('customer', '客戶')->searchable()->sortable(),
        Column::make('region', '地區')->toggleable()->visibleFrom('md'),
        Column::make('status', '狀態')->badge(['已付款' => 'success', '待付款' => 'warning', '已退款' => 'danger']),
        ColumnGroup::make('金額', [
            Column::make('price', '單價')->numeric()->align('end')->sortable(),
            Column::make('qty', '數量')->align('end')->sortable()->summarize(Sum::make()),
            Column::make('subtotal', '小計')->formula('=price * qty')->numeric()->align('end')->sortable()
                ->summarize([Sum::make('本頁')->page(), Sum::make(), Formula::using('=ROUND(SUM(subtotal) * 1.05, 0)', '含稅')]),
            Column::make('discount', '折扣後')->formula('=IF(qty >= 10, subtotal * 0.9, subtotal)')->numeric()->align('end'),
        ])->key('amount'),
        Column::make('paid', '已確認')->boolean()->align('center'),
        Column::make('created_at', '建立時間')->dateTime()->sortable()->toggleable(hiddenByDefault: true),
        Column::make('note', '備註')->collapsible()->placeholder('—'),
        Column::make('address', '收件地址')->collapsible(),
    ])
    ->records($orders())
    ->rowKey('number')
    ->queryStringIdentifier('orders')
    ->caption('訂單（記憶體資料源）')
    ->filters([
        SelectFilter::make('status', '狀態')->options(['已付款' => '已付款', '待付款' => '待付款', '已退款' => '已退款'])->multiple(),
        SelectFilter::make('region', '地區')->options(['北區' => '北區', '中區' => '中區', '南區' => '南區']),
        TernaryFilter::make('paid', '已確認'),
        DateFilter::make('created_at', '建立日期')->range('-30d')->presets(['-7d' => '最近 7 天', '-30d' => '最近 30 天']),
    ])
    ->groups([Group::make('region', '地區')->collapsible(), Group::make('status', '狀態')])
    ->defaultSort('number')
    ->paginate(8, [8, 16, 50])
    ->reorderableColumns()
    ->stickyHeader()
    ->stickyFooter()
    ->maxHeight('lg')
    ->stackOn('md')
    ->striped()
    ->detail(fn (array $order) => new HtmlString('<p class="text-sm text-slate-500">建立者：'.e($order['owner']).'</p>'))
    ->request(Request::create('http://localhost/table-demo', 'GET', $query));

$cases = [
    // ---- Pagination ----
    'pagination_middle' => Pagination::make($length(95, 10, 5)),
    'pagination_first' => Pagination::make($length(95, 10, 1))->onEachSide(1)->label('訂單分頁'),
    'pagination_last_no_summary' => Pagination::make($length(95, 10, 10))->showSummary(false),
    'pagination_single_hidden' => Pagination::make($length(5, 10, 1)),
    'pagination_single_shown' => Pagination::make($length(5, 10, 1))->hideWhenSinglePage(false),
    'pagination_appends' => Pagination::make($length(40, 10, 2, 'http://localhost/orders/', 'orders_page', ['orders' => ['search' => '王 小明', 'columns' => ['', 'region']], 'tab' => 'a&b'])),
    'pagination_simple' => Pagination::make($simple(11, 10, 3)),
    'pagination_simple_last' => Pagination::make($simple(4, 10, 2)),
    'pagination_linker' => Pagination::make($length(30, 10, 2))->linkerPaginate('goToPage', ['tab' => 'all']),
    'pagination_render' => Pagination::make($length(30, 10, 2))->key('orders-pages')->renderPagesWith(App\Component\Card\CardController::class, '#orders', 'components', ['mode' => 'list']),
    'pagination_empty' => Pagination::make($length(0, 10, 1))->hideWhenSinglePage(false),
    // ---- Table ----
    'table_orders_default' => $ordersTable(),
    'table_orders_state' => $ordersTable([
        'orders' => [
            'search' => '王', 'sort' => 'price', 'direction' => 'desc',
            'filters' => ['status' => ['已付款', '待付款'], 'paid' => '1'],
            'per_page' => '16', 'columns' => ['', 'created_at'], 'order' => ['amount', 'number', 'total', 'subtotal', 'price'], 'group' => 'region',
        ],
        'orders_page' => '1', 'tab' => 'x',
    ]),
    'table_orders_page2_period' => $ordersTable(['orders' => ['filters' => ['created_at' => ['period' => '-7d']], 'group' => '-'], 'orders_page' => '2']),
    'table_orders_date_error' => $ordersTable(['orders' => ['filters' => ['created_at' => ['from' => '2026-12-10', 'to' => '2026-12-01']]]]),
    'table_orders_date_range_error' => $ordersTable(['orders' => ['filters' => ['created_at' => ['from' => '2025-01-01', 'to' => '2025-01-31'], 'region' => '南區']]]),
    'table_orders_custom_dates' => $ordersTable(['orders' => ['filters' => ['created_at' => ['from' => '2026/11/20', 'to' => '2026-11-27'], 'region' => 'nope'], 'sort' => 'subtotal']]),
    'table_plans_transposed' => Table::make([
            Column::make('price', '月費')->money('TWD')->summarize(Average::make('平均')),
            Column::make('seats', '席位')->numeric(),
            Column::make('storage', '儲存空間')->suffix(' GB'),
            Column::make('per_seat', '每席成本')->formula('=ROUND(price / seats, 1)'),
            Column::make('sso', 'SSO')->boolean(),
            Column::make('support', '支援')->formatStateUsing(fn (string $state) => Badge::make($state)->color('info')),
        ])
        ->records([
            ['name' => '入門', 'price' => 290, 'seats' => 3, 'storage' => 50, 'sso' => false, 'support' => 'Email'],
            ['name' => '團隊', 'price' => 990, 'seats' => 10, 'storage' => 500, 'sso' => true, 'support' => '工作日'],
            ['name' => '企業', 'price' => 4990, 'seats' => 100, 'storage' => 5000, 'sso' => true, 'support' => '24/7'],
        ])
        ->rowKey('name')->queryStringIdentifier('plans')->transpose()->recordTitle('name')->caption('方案比較')
        ->request(Request::create('http://localhost/table-demo', 'GET', [])),
    'table_formats' => Table::make([
            Column::make('name', '名稱')->limit(6)->description(fn (array $r) => $r['tag'] ?? null)->copyable(label: '複製名稱'),
            Column::make('amount', '金額')->money('USD', 2)->align('end'),
            Column::make('ratio', '比例')->numeric(2, ',', '.')->suffix('%'),
            Column::make('when', '日期')->date('Y/m/d (D)'),
            Column::make('flag', '旗標')->boolean('有', '無'),
            Column::make('state', '狀態')->badge(fn ($state) => $state === 'ok' ? 'success' : 'danger')->placeholder('—'),
            Column::make('bad', '錯誤')->formula('=amount / zero'),
            Column::make('loop_a', '循環')->formula('=loop_b + 1'),
            Column::make('loop_b', '循環 B')->formula('=loop_a + 1')->hidden(),
            Column::make('wide', '合併')->colspan(fn (array $r) => $r['span'] ?? 1),
            Column::make('next', '下一欄')->prefix('#'),
            Column::make('label_html', new HtmlString('<em>HTML</em> 標題'))->stateUsing(fn (array $r) => strtoupper($r['name'])),
        ])
        ->records([
            ['name' => '非常長的名稱需要截斷', 'tag' => '標記', 'amount' => 1234.5, 'zero' => 0, 'ratio' => 12.345, 'when' => '2026-11-12 08:30:00', 'flag' => 1, 'state' => 'ok', 'wide' => 'A', 'span' => 2, 'next' => 'x'],
            ['name' => 'B&C', 'amount' => -5, 'zero' => 0, 'ratio' => '7', 'when' => '2026-01-02', 'flag' => 0, 'state' => '', 'wide' => 'B', 'next' => 'y'],
            ['name' => '', 'amount' => null, 'zero' => 0, 'ratio' => null, 'when' => null, 'flag' => null, 'state' => 'bad', 'wide' => null, 'next' => null],
        ])
        ->key('formats')->label('格式')->emptyState('空')
        ->request(Request::create('http://localhost/formats', 'GET', [])),
    'table_editable' => Table::make([
            Column::make('id', 'ID'),
            ToggleColumn::make('active', '啟用'),
            ToggleColumn::make('vip', 'VIP')->linkerUpdate('updateCell', ['scope' => 'users']),
            TextInputColumn::make('qty', '數量')->type('number')->step(1)->inputPlaceholder('0')->maxLength(4)->inputName('items[{key}][qty]'),
            SelectColumn::make('role', '角色')->options(['admin' => '管理員', 'user' => '使用者'])->emptyOption('（未指定）')->disabled(fn (array $r) => $r['id'] === 2),
            ImageColumn::make('photos', '照片')->size('sm')->circular()->preview()->stackLimit(1),
            ImageColumn::make('avatar', '頭像')->alt('頭像'),
        ])
        ->records([
            ['id' => 1, 'active' => true, 'vip' => false, 'qty' => 3, 'role' => 'admin', 'photos' => ['/a.jpg', 'https://cdn.test/b.png', 'javascript:alert(1)'], 'avatar' => '/me.png'],
            ['id' => 2, 'active' => false, 'vip' => true, 'qty' => null, 'role' => null, 'photos' => [], 'avatar' => null],
        ])
        ->rowKey('id')->key('editable')
        ->request(Request::create('http://localhost/users', 'GET', [])),
    'table_summaries_grouped' => Table::make([
            Column::make('team', '團隊'),
            Column::make('name', '姓名')->sortable(),
            Column::make('score', '分數')->numeric(1)->summarize([Count::make(), Min::make(), Max::make(), Average::make()]),
            Column::make('bonus', '獎金')->money('TWD')->summarize(Sum::make()->page()),
        ])
        ->records([
            ['team' => 'B', 'name' => '乙', 'score' => 70, 'bonus' => 100],
            ['team' => 'A', 'name' => '甲', 'score' => 88.5, 'bonus' => 300],
            ['team' => 'A', 'name' => '丙', 'score' => 91, 'bonus' => 250],
            ['team' => null, 'name' => '丁', 'score' => '', 'bonus' => 0],
        ])
        ->groupBy(Group::make('team', '團隊')->collapsible(collapsed: true))
        ->summaryLabels(['page' => '頁小計'])
        ->key('scores')
        ->request(Request::create('http://localhost/scores', 'GET', ['sort' => 'name', 'direction' => 'desc'])),
    'table_linker' => Table::make([
            Column::make('position', '#'),
            Column::make('title', '標題')->linkerSort('sortBy', ['list' => 'todo']),
            Column::make('owner', '負責人')->sortUrl(fn (Column $c, string $direction) => '/todo?sort=owner&direction='.$direction)->sortDirection('asc'),
            Column::make('due', '期限')->sortable()->collapsible(),
        ])
        ->records([
            ['id' => 7, 'position' => 1, 'title' => 'A', 'owner' => 'x', 'due' => '2026-12-05'],
            ['id' => 9, 'position' => 2, 'title' => 'B', 'owner' => 'y', 'due' => '2026-12-01'],
        ])
        ->rowKey('id')->queryStringIdentifier('todo')
        ->reorderable('position', 'reorder', ['list' => 'todo'])
        ->linkerNavigation('navigate', ['mode' => 'stateless', 'path' => 'a/b'])
        ->paginate(5)
        ->request(Request::create('http://localhost/todo', 'GET', ['todo' => ['search' => 'zzz'], 'other_page' => '3'])),
    'table_paginated_source' => Table::make([Column::make('n', '編號')->sortable()->searchable()])
        ->records((new LengthAwarePaginator([['n' => 11], ['n' => 12]], 12, 10, 2, ['path' => 'http://localhost/nums', 'pageName' => 'page']))->appends(['x' => '1']))
        ->key('nums')->filters([Filter::make('even', '偶數')])
        ->request(Request::create('http://localhost/nums', 'GET', ['search' => '1', 'filters' => ['even' => '1']])),
    'table_inline_filters' => Table::make([Column::make('name', '名稱'), Column::make('shipped_at', '出貨')->dateTime('Y-m-d H:i')])
        ->records([
            ['name' => 'a', 'shipped_at' => '2026-12-02 10:15:00', 'gift' => true, 'kind' => 'x'],
            ['name' => 'b', 'shipped_at' => null, 'gift' => false, 'kind' => 'y'],
            ['name' => 'c', 'shipped_at' => '2026-11-30 23:59:00', 'gift' => true, 'kind' => 'x'],
        ])
        ->filtersLayout('inline')
        ->filters([
            Filter::make('gift', '禮物'),
            TernaryFilter::make('shipped', '已出貨')->field('shipped_at')->nullable()->trueLabel('已出')->falseLabel('未出')->placeholder('不限'),
            SelectFilter::make('kind', '種類')->options(['x' => 'X 類', 'y' => 'Y 類'])->default('x')->placeholder('任何'),
            DateTimeFilter::make('shipped_at', '出貨時間')->multiple(2)->presets(['-1d' => '最近 1 天']),
        ])
        ->key('ship')
        ->request(Request::create('http://localhost/ship', 'GET', ['filters' => ['gift' => '1', 'shipped' => '1', 'shipped_at' => [['period' => '-2d'], ['from' => '2026-11-30T20:00', 'to' => '2026-11-30']]]])),
    'table_empty' => Table::make([Column::make('a', 'A'), Column::make('b', 'B')->collapsible()])->key('empty')->caption(new HtmlString('<strong>空</strong>表'))
        ->detail(fn ($r) => 'x', '明細')->request(Request::create('http://localhost/', 'GET', [])),
];

$out = [];
foreach ($cases as $k => $c) { $out[$k] = $c->toHtml(); }
file_put_contents(base_path('../CGWebFrameworkRust/crates/cg-component/tests/fixtures/php/table.json'), json_encode($out, JSON_PRETTY_PRINT|JSON_UNESCAPED_UNICODE|JSON_UNESCAPED_SLASHES)."\n");
echo count($out), " cases\n";
