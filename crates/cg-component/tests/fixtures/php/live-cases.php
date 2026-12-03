<?php
// Renders the cases in live.json. Run from the PHP repository:
//   php artisan tinker --execute="$(tail -n +5 ../CGWebFrameworkRust/crates/cg-component/tests/fixtures/php/live-cases.php)"

use App\Component\Link\Link;
use App\Component\TextInput\TextInput;
use App\Component\TextArea\TextArea;
use App\Component\Select\Select;
use App\Component\Checkbox\Checkbox;
use App\Component\Toggle\Toggle;
use App\Component\SegmentedControl\SegmentedControl;
use App\Component\FieldSet\FieldSet;
use App\Component\Modal\Modal;
use App\Component\Button\Button;
use App\Component\Label\Label;
use App\Schema\Actions;
use App\Component\Badge\Badge;
use App\Component\Stack\Stack;
use App\Component\Card\Card;
use App\Component\Card\CardController;
use App\Component\Alert\Alert;
use App\Component\ProgressBar\ProgressBar;
$cases = [
 'link_new_tab' => Link::make('Docs', '/docs')->variant('ghost')->newTab()->rel('help')->icon('info', 'after'),
 'link_disabled' => Link::make('Gone', '/x')->disabled()->stateSet('a', 1),
 'link_download_icon_only' => Link::make('Get', 'https://x.test/f.pdf')->download('f.pdf')->icon('check')->iconOnly(),
 'text_input_full' => TextInput::make('user.email', 'Email')->type('email')->value('a@b.test')->placeholder('you@x')->autocomplete('email')->maxLength(80)->required()->helperText('We never share it')->error('Taken')->live('check'),
 'text_input_number' => TextInput::make('qty')->type('number')->min(1)->max(9)->step(0.5)->readOnly()->id('qty-1')->attribute('class', 'w-20')->attribute('data-x', 'y'),
 'text_area' => TextArea::make('notes', 'Notes')->rows(3)->value('<b>hi</b>')->disabled()->helperText('Optional'),
 'select_grouped' => Select::make('city', 'City')->placeholder('Pick one')->required()->options(['tpe' => 'Taipei', 'Japan' => ['tyo' => 'Tokyo', 'osa' => 'Osaka']])->selected('osa'),
 'select_placeholder' => Select::make('city')->placeholder('Pick one')->options(['tpe' => 'Taipei']),
 'select_multiple' => Select::make('tags', 'Tags')->multiple()->options(['a' => 'A', 'b' => 'B', 'c' => 'C'])->selected(['a', 'c'])->error('Pick fewer'),
 'checkbox' => Checkbox::make('terms', 'I agree')->checked()->required()->error('Required'),
 'checkbox_plain' => Checkbox::make('flag')->value('yes')->uncheckedValue(null)->disabled(),
 'toggle' => Toggle::make('alerts', 'Alerts')->color('success')->size('lg')->inline()->readOnly()->helperText('Push only'),
 'segmented' => SegmentedControl::make('view', 'View')->options(['grid' => 'Grid', 'list' => 'List', 'map' => 'Map'])->selected('list')->disableOptions(['map'])->size('sm')->required()->error('Bad')->helperText('How to show'),
 'segmented_unlabelled' => SegmentedControl::make('mode')->options(['a' => 'A'])->disabled(),
 'field_set' => FieldSet::make('Account', [TextInput::make('name', 'Name')])->key('acct')->description('Basics')->columns(3)->disabled()->hideLegend(),
 'modal_full' => Modal::make('edit_user', 'Edit user')->description('Change details')->variant('right')->static()->autofocus('#name')->body([TextInput::make('name', 'Name')])->footer([Button::make('Cancel')->closesModal('edit_user'), Link::make('Help', '/help')]),
 'modal_label_only' => Modal::make('peek.panel')->label('Preview')->closeButton(false)->body('Hello'),
 'label_hidden' => Label::make('Search', 'q')->visuallyHidden(),
 'node_hidden_badge' => Badge::make('Gone')->hidden(),
 'node_stack_skips_hidden' => Stack::make([Badge::make('A'), Badge::make('B')->visible(false), Badge::make('C')]),
 'node_render_blade_button' => Button::make('Reload')->renderObject('panel', ['render', 'state:read'])->renderBlade(CardController::class, 'components', ['pageSize' => 10, 'user_id' => 3], '#out'),
 'node_render_auto_stack' => Stack::make([Badge::make('Loading')])->attribute('id', 'report')->renderAuto(CardController::class, params: ['id' => 3]),
 'node_attribute_tokens' => Badge::make('T')->attribute('aria-describedby', 'a')->attributeTokens('aria-describedby', ['b', 'a', 'c']),
 'node_linker_call_full' => Button::make('Save')->linkerCall('save', args: ['id' => 3], extra: ['x' => 1], confirm: 'Sure?', debounce: 200, prevent: false),
 'node_linker_call_link' => Link::make('Open', '/x')->linkerCall('open')->renderObject('nav'),
 'node_disabled_link_drops_interactions' => Link::make('Off', '/x')->disabled()->renderObject('nav')->linkerCall('open'),
 'node_select_linker_call' => Select::make('sort')->options(['a' => 'A'])->linkerCall('sort', on: 'change', prevent: false)->renderObject('list'),
 'node_toggle_field_methods' => Toggle::make('dark', 'Dark mode')->required()->error('Pick')->state('theme.dark')->value('on')->uncheckedValue('off')->class('x')->renderObject('prefs'),
 'node_label_attributes' => Label::make('Name', 'n')->attributes(['data-x' => '1', 'class' => 'big'])->renderObject('lbl'),
 'node_card_key_title_body' => Card::make()->title('Later')->key('c-1')->body([Badge::make('X'), Badge::make('Y')])->renderObject('card-obj'),
 'node_alert_key_render_object' => Alert::make('Hi')->key('a-9')->renderObject('mine')->attribute('data-q', '1'),
 'node_alert_dismissible_overrides_object' => Alert::make('Hi')->key('a-9')->renderObject('mine')->dismissible(),
 'node_field_set_render_object' => FieldSet::make('L', [TextInput::make('a')])->key('fs')->renderObject('form-1')->attributeTokens('aria-label', 'x'),
 'node_modal_components' => Modal::make('m1', 'T')->body([Badge::make('A'), Badge::make('B')])->renderObject('modal-obj'),
 'node_progress_label' => ProgressBar::make()->label('Sync')->value(5)->renderObject('p'),
 'actions_with_link' => Actions::make([Button::make('Save'), Link::make('Cancel', '/back')->variant('outline')]),
];
$out = [];
foreach ($cases as $k => $c) { $out[$k] = $c->toHtml(); }
file_put_contents(base_path('../CGWebFrameworkRust/crates/cg-component/tests/fixtures/php/live.json'), json_encode($out, JSON_PRETTY_PRINT|JSON_UNESCAPED_UNICODE|JSON_UNESCAPED_SLASHES)."\n");
echo count($out), " cases\n";
