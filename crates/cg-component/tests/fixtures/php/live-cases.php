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
 'actions_with_link' => Actions::make([Button::make('Save'), Link::make('Cancel', '/back')->variant('outline')]),
];
$out = [];
foreach ($cases as $k => $c) { $out[$k] = $c->toHtml(); }
file_put_contents(base_path('../CGWebFrameworkRust/crates/cg-component/tests/fixtures/php/live.json'), json_encode($out, JSON_PRETTY_PRINT|JSON_UNESCAPED_UNICODE|JSON_UNESCAPED_SLASHES)."\n");
echo count($out), " cases\n";
