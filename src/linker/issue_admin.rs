use cg_component::runtime::linker::{self, Action, Args, LinkerComponent, LinkerContext, LinkerResponse};
use laravel::db::col;
use laravel::view::Html;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::lang;
use crate::linker::actions::{action, fragment};
use crate::linker::validation::Rules;
use crate::models::issue_enum::STATUSES;
use crate::models::{Issue, User};
use crate::modules::issue::label;
use crate::modules::issue_admin::{FRAGMENT, SORTABLE, TableState};

pub fn register() {
    linker::register::<IssueAdminLinker>();
}

pub(crate) async fn mount(user: &User) -> laravel::Result<Html> {
    Ok(Html::raw(
        linker::mount::<IssueAdminLinker, User>(user, Args::new()).await?.html(),
    ))
}

// ---------------------------------------------------------------- Linker

/// The admin table's Linker (PHP `IssueAdminLinker`). Every row of a bulk action passes the
/// policy again: the client's selection is never trusted.
#[derive(Default, Serialize, Deserialize)]
pub struct IssueAdminLinker {
    state: TableState,
}

impl LinkerComponent for IssueAdminLinker {
    const ALIAS: &'static str = "issueAdmin";
    const METHODS: &'static [&'static str] = &[
        "filter",
        "sort",
        "page",
        "assign",
        "status",
        "bulkStatus",
        "bulkAssign",
        "bulkDelete",
    ];
    const ALLOWS_REFERER_URLS: &'static [&'static str] = &["/admin/issue", "/admin/issue/*"];

    async fn call(&mut self, context: &LinkerContext, method: &str, args: Args) -> laravel::Result<LinkerResponse> {
        let locale = lang::linker_locale(context);
        let policy = || LinkerResponse::policy(&lang::trans(&locale, "linker.policy", &[]));
        let user_id: i64 = context.user.parse().unwrap_or_default();
        let Some(user) = User::find(user_id).await? else {
            return Ok(policy());
        };
        let mut rules = Rules::new(&args, &locale);
        let missing =
            || LinkerResponse::fail(linker::FailureKind::Service).message(&lang::trans(&locale, "issue.missing", &[]));

        Ok(match method {
            "filter" | "sort" | "page" if !user.is_admin().await? => policy(),
            "filter" => {
                let keyword = rules.string("keyword", false, 64).unwrap_or_default();
                let status = rules.string("status", false, 255).unwrap_or_default();
                let product = rules.string("product", false, 255).unwrap_or_default();
                let handler = rules.string("handler", false, 255).unwrap_or_default();
                if !rules.passes() {
                    return Ok(rules.failed());
                }
                self.state.keyword = keyword.trim().to_owned();
                self.state.status = status;
                self.state.product = product;
                self.state.handler = handler;
                // 換條件要回第一頁，否則會停在一個不存在的頁碼上
                self.state.page = 1;
                let count = self.state.query().count().await?;
                self.table(LinkerResponse::ok().data("matchCount", count))
            }
            "sort" => {
                let Some(by) = rules.string("by", true, 64) else {
                    return Ok(rules.failed());
                };
                let by = if SORTABLE.contains(&by.as_str()) {
                    by
                } else {
                    "updated_at".to_owned()
                };
                self.state.dir = if self.state.sort == by && self.state.dir == "asc" {
                    "desc"
                } else {
                    "asc"
                }
                .to_owned();
                self.state.sort = by;
                self.table(LinkerResponse::ok())
            }
            "page" => {
                let Some(page) = rules.integer_between("page", true, 1, i64::MAX) else {
                    return Ok(rules.failed());
                };
                self.state.page = u64::try_from(page).unwrap_or(1);
                self.table(LinkerResponse::ok())
            }
            "assign" => {
                let id = rules.integer("id", true);
                let target = rules.integer("user", false);
                let Some(id) = id.filter(|_| rules.passes()) else {
                    return Ok(rules.failed());
                };
                let Some(mut issue) = Issue::find(id).await? else {
                    return Ok(missing());
                };
                if !issue.can_be_assigned_by(&user).await? {
                    return Ok(policy());
                }
                let handler = match target.filter(|id| *id != 0) {
                    Some(id) => match User::find(id).await? {
                        Some(handler) => Some(handler),
                        None => {
                            return Ok(LinkerResponse::validation([(
                                "user",
                                lang::trans(&locale, "issue.validation.handler", &[]).as_str(),
                            )]));
                        }
                    },
                    None => None,
                };
                crate::actions::issues::assign_handler(&mut issue, &user, handler.as_ref()).await?;
                let name = handler.map_or_else(|| "—".to_owned(), |h| h.name);
                self.table(LinkerResponse::ok()).then(Action::toast(
                    "success",
                    &lang::trans(
                        &locale,
                        "issue.assigned",
                        &[("code", issue.code.clone()), ("name", name)],
                    ),
                ))
            }
            "status" => {
                let id = rules.integer("id", true);
                let status = rules.string("status", true, 255);
                let (Some(id), Some(status)) = (id, status) else {
                    return Ok(rules.failed());
                };
                let Some(mut issue) = Issue::find(id).await? else {
                    return Ok(missing());
                };
                if !STATUSES.contains(&status.as_str()) {
                    return Ok(missing());
                }
                if !issue.can_be_transitioned_by(&user).await? {
                    return Ok(policy());
                }
                let from = label(&locale, "status", &issue.status);
                if !crate::actions::issues::transition(&locale, &mut issue, &user, &status, true).await? {
                    return Ok(LinkerResponse::fail(linker::FailureKind::Service).message(&lang::trans(
                        &locale,
                        "issue.transition_denied",
                        &[("from", from), ("to", label(&locale, "status", &status))],
                    )));
                }
                self.table(LinkerResponse::ok()).then(Action::toast(
                    "success",
                    &lang::trans(
                        &locale,
                        "issue.status_changed",
                        &[("status", label(&locale, "status", &status))],
                    ),
                ))
            }
            _ => self.bulk(&user, &locale, method, &mut rules).await?,
        })
    }
}

impl IssueAdminLinker {
    /// The rows redraw for the current state.
    fn table(&self, response: LinkerResponse) -> LinkerResponse {
        response
            .data("sortBy", &self.state.sort)
            .data("sortDir", &self.state.dir)
            .data("page", self.state.page)
            .then(fragment("#issue-admin-rows", FRAGMENT, self.state.params(), false))
    }

    /// `bulkStatus`, `bulkAssign`, `bulkDelete`: each issue passes its own policy check.
    async fn bulk(
        &self,
        user: &User,
        locale: &str,
        method: &str,
        rules: &mut Rules<'_>,
    ) -> laravel::Result<LinkerResponse> {
        let ids = rules.integers("ids");
        if ids.is_empty() {
            rules.fail("ids", "required", &[]);
        } else if ids.len() > 200 {
            rules.fail("ids", "max.array", &[("max", "200".to_owned())]);
        }
        let status = (method == "bulkStatus")
            .then(|| rules.string("status", true, 255))
            .flatten();
        let target = (method == "bulkAssign").then(|| rules.integer("user", true)).flatten();
        if !rules.passes() {
            return Ok(rules.failed());
        }

        let issues: Vec<Issue> = Issue::query().filter(col("id").is_in(&ids)).get().await?;
        let (mut done, mut skipped) = (0, 0);
        match method {
            "bulkStatus" => {
                let status = status.unwrap_or_default();
                if !STATUSES.contains(&status.as_str()) {
                    return Ok(LinkerResponse::validation([(
                        "status",
                        lang::trans(locale, "issue.validation.status", &[]).as_str(),
                    )]));
                }
                for mut issue in issues {
                    if issue.can_be_transitioned_by(user).await?
                        && crate::actions::issues::transition(locale, &mut issue, user, &status, true).await?
                    {
                        done += 1;
                    } else {
                        skipped += 1;
                    }
                }
            }
            "bulkAssign" => {
                let Some(handler) = User::find(target.unwrap_or_default()).await? else {
                    return Ok(LinkerResponse::validation([(
                        "user",
                        lang::trans(locale, "issue.validation.handler", &[]).as_str(),
                    )]));
                };
                for mut issue in issues {
                    if issue.can_be_assigned_by(user).await? {
                        crate::actions::issues::assign_handler(&mut issue, user, Some(&handler)).await?;
                        done += 1;
                    } else {
                        skipped += 1;
                    }
                }
            }
            _ => {
                let allowed = user.is_admin().await?;
                for issue in issues {
                    if allowed {
                        issue.delete().await?;
                        done += 1;
                    } else {
                        skipped += 1;
                    }
                }
            }
        }
        let message = lang::trans(
            locale,
            "issue.bulk_result",
            &[("done", done.to_string()), ("skipped", skipped.to_string())],
        );
        Ok(self
            .table(LinkerResponse::ok().data("selected", Value::Array(Vec::new())))
            .then(Action::toast(if done > 0 { "success" } else { "warning" }, &message))
            // 動作做完把勾選清掉，否則使用者會對著已經變更的列再按一次
            .then(action("state.clear", json!({ "scope": "issueAdminSelection" }))))
    }
}
