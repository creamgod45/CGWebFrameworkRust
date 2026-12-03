//! The main menu (PHP `MenuViewComposer` + `MenuContext`): module groups with their sub-pages,
//! the current detail page as a "you are here" child, admin and account entries.

use serde::Serialize;

use crate::lang;

/// Module groups, in PHP's order.
const GROUPS: [&str; 7] = ["warehouse", "customer", "file", "note", "issue", "ticket", "budget"];

/// Parameterless GET routes per group (PHP discovers them from the route table), by name.
const CHILDREN: &[(&str, &str)] = &[
    ("warehouse.catalog", "/warehouse/catalog"),
    ("warehouse.inventory", "/warehouse/inventory"),
    (
        "warehouse.material-requests.create",
        "/warehouse/material-requests/create",
    ),
    ("warehouse.material-requests.index", "/warehouse/material-requests"),
    ("warehouse.movements", "/warehouse/movements"),
    (
        "warehouse.production-orders.create",
        "/warehouse/production-orders/create",
    ),
    ("warehouse.production-orders.index", "/warehouse/production-orders"),
];

/// Groups whose page swaps through a render fragment (PHP `RENDERABLE`): fragment, mode.
const RENDERABLE: &[(&str, &str, &str)] = &[
    ("customer.index", "customer", "list"),
    ("file.index", "file", "list"),
    ("note.index", "note", "list"),
    ("issue.index", "issue", "list"),
    ("ticket.index", "ticket", "list"),
    ("profile.show", "profile", "page"),
    ("budget.index", "budget", "page"),
];

#[derive(Clone, Debug, Serialize)]
pub struct MenuItem {
    pub url: String,
    pub name: String,
    pub is_active: bool,
    pub children: Vec<Self>,
    /// `(fragment name, mode)` for `menuNavigate`.
    pub render: Option<(String, String)>,
}

/// The route name a path belongs to (PHP `MenuContext::fromUrl`), and whether it has a parameter.
#[must_use]
pub fn route_name(path: &str) -> Option<(String, bool)> {
    let path = path.split(['?', '#']).next().unwrap_or_default().trim_end_matches('/');
    let segments: Vec<&str> = path
        .trim_start_matches('/')
        .split('/')
        .filter(|s| !s.is_empty())
        .collect();
    let name = match segments.as_slice() {
        ["login"] => ("login", false),
        ["register"] => ("register", false),
        ["logout"] => ("logout", false),
        ["profile"] => ("profile.show", false),
        ["admin", "issue"] => ("admin.issue.index", false),
        [group, "index"] if GROUPS.contains(group) => return Some((format!("{group}.index"), false)),
        [group, "view", _] if GROUPS.contains(group) => return Some((format!("{group}.view"), true)),
        ["warehouse"] => ("warehouse.index", false),
        ["warehouse", "inventory" | "movements" | "catalog"] => {
            return Some((format!("warehouse.{}", segments[1]), false));
        }
        ["warehouse", list @ ("material-requests" | "production-orders")] => {
            return Some((format!("warehouse.{list}.index"), false));
        }
        [
            "warehouse",
            list @ ("material-requests" | "production-orders"),
            "create",
        ] => {
            return Some((format!("warehouse.{list}.create"), false));
        }
        ["warehouse", list @ ("material-requests" | "production-orders"), _] => {
            return Some((format!("warehouse.{list}.show"), true));
        }
        _ => return None,
    };
    Some((name.0.to_owned(), name.1))
}

/// Laravel `Str::is`: `*` matches anything.
fn is(name: Option<&str>, pattern: &str) -> bool {
    name.is_some_and(|name| match pattern.strip_suffix('*') {
        Some(prefix) => name.starts_with(prefix),
        None => name == pattern,
    })
}

fn render_for(route: &str) -> Option<(String, String)> {
    RENDERABLE
        .iter()
        .find(|(name, _, _)| *name == route)
        .map(|(_, fragment, mode)| ((*fragment).to_owned(), (*mode).to_owned()))
}

/// The menu for `path`; `detail_label` names the current detail page (`客戶：王小明`).
#[must_use]
pub fn build(locale: &str, path: &str, logged_in: bool, is_admin: bool, detail_label: Option<&str>) -> Vec<MenuItem> {
    let current = route_name(path);
    let current_name = current.as_ref().map(|(name, _)| name.as_str());
    let t = |key: &str| lang::trans(locale, key, &[]);
    let mut menus = Vec::new();

    for group in GROUPS {
        let mut children: Vec<MenuItem> = CHILDREN
            .iter()
            .filter(|(name, _)| name.starts_with(&format!("{group}.")))
            .map(|(name, url)| MenuItem {
                url: (*url).to_owned(),
                name: t(name),
                is_active: is(current_name, name),
                children: Vec::new(),
                render: None,
            })
            .collect();
        // 帶參數的明細頁：用當前網址補成「你在這裡」的子項目
        if let Some((name, true)) = &current
            && name.starts_with(&format!("{group}."))
        {
            let label = t(name);
            children.push(MenuItem {
                url: path.to_owned(),
                name: detail_label.map_or_else(|| label.clone(), |detail| format!("{label}：{detail}")),
                is_active: true,
                children: Vec::new(),
                render: None,
            });
        }
        let index = format!("{group}.index");
        menus.push(MenuItem {
            url: if group == "warehouse" {
                "/warehouse".to_owned()
            } else {
                format!("/{group}/index")
            },
            name: t(&index),
            is_active: is(current_name, &format!("{group}.*")),
            children,
            render: render_for(&index),
        });
    }

    // Rust 版另外列出已搬過來的 demo 頁（PHP 版由首頁連過去）
    let demos = [
        ("/render-demo", "renderBlade"),
        ("/calculator-demo", "計算機"),
        ("/table-demo", "表格"),
        ("/test/index", "Linker 測試"),
        ("/test/stateless-transfer", "跨倉調貨"),
        ("/components", "元件"),
        ("/runtime", "Runtime"),
    ];
    menus.push(MenuItem {
        url: "/".to_owned(),
        name: "Demo".to_owned(),
        is_active: demos.iter().any(|(url, _)| path.trim_end_matches('/') == *url),
        children: demos
            .iter()
            .map(|(url, name)| MenuItem {
                url: (*url).to_owned(),
                name: (*name).to_owned(),
                is_active: path.trim_end_matches('/') == *url,
                children: Vec::new(),
                render: None,
            })
            .collect(),
        render: None,
    });

    if logged_in && is_admin {
        menus.push(MenuItem {
            url: "/admin/issue".to_owned(),
            name: t("issue.admin.title"),
            is_active: is(current_name, "admin.issue.*"),
            children: Vec::new(),
            render: Some(("issue-admin".to_owned(), "table".to_owned())),
        });
    }

    if logged_in {
        menus.push(MenuItem {
            url: "/profile".to_owned(),
            name: t("profile.title"),
            is_active: is(current_name, "profile.*"),
            children: Vec::new(),
            render: render_for("profile.show"),
        });
        menus.push(MenuItem {
            url: "/logout".to_owned(),
            name: t("auth.logout_button"),
            is_active: false,
            children: Vec::new(),
            render: None,
        });
    } else {
        for (name, url, key) in [
            ("login", "/login", "view.components.login.button"),
            ("register", "/register", "view.components.register.button"),
        ] {
            menus.push(MenuItem {
                url: url.to_owned(),
                name: t(key),
                is_active: is(current_name, name),
                children: Vec::new(),
                render: None,
            });
        }
    }
    menus
}

/// `cg_menu(detail)`: the menu for the shared `locale`, `current_path`, `auth_user` and
/// `menu_is_admin` (see `share_layout`).
pub fn register(views: &mut laravel::view::ViewConfig) {
    use laravel::view::minijinja::{State, Value};

    views.minijinja(|environment| {
        environment.add_function("cg_menu", |state: &State, detail: Option<String>| {
            let text = |name: &str| state.lookup(name).and_then(|v| v.as_str().map(str::to_owned));
            let locale = text("locale").unwrap_or_else(lang::default_locale);
            let path = text("current_path").unwrap_or_else(|| "/".to_owned());
            let logged_in = state
                .lookup("auth_user")
                .is_some_and(|value| !value.is_none() && !value.is_undefined());
            let is_admin = state.lookup("menu_is_admin").is_some_and(|value| value.is_true());
            Value::from_serialize(build(&locale, &path, logged_in, is_admin, detail.as_deref()))
        });
    });
}
