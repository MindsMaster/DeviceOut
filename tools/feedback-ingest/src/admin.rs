use std::path::Path;
use std::sync::Mutex;
use std::time::Instant;

use crate::assets;
use crate::config::{Config, Hit, Limits};
use crate::erase;
use crate::http::{Request, Response};
use crate::index::Index;
use crate::session;
use crate::stats::{compute_stats, pairs_json, Window};
use crate::store::{
    list_tickets, load_ticket, safe_ticket, set_handled, ticket_ms, valid_ticket_id, Stored,
};
use crate::util::{
    b64, client_ip, ct_eq, esc, header_value, html, json_ok, now_epoch, over_limit, parse_offset,
    prune, query_of, query_param, text, Resp,
};

const FORM_MAX_BODY: usize = 4096;
const LOCKED: &str = "密码错误次数过多，请 1 小时后重试";

pub fn handle_get(
    req: &Request,
    path: &str,
    cfg: &Config,
    state: &Mutex<Limits>,
    index: &Mutex<Index>,
) -> Resp {
    if path == "/" {
        return text(200, "ok");
    }
    let Some(rest) = path.strip_prefix(&format!("/{}", cfg.admin_path)) else {
        return text(404, "not found");
    };
    handle_admin(req, rest, cfg, state, index)
}

fn handle_admin(
    req: &Request,
    rest: &str,
    cfg: &Config,
    state: &Mutex<Limits>,
    index: &Mutex<Index>,
) -> Resp {
    if let Some(resp) = admin_gate(req, cfg, state) {
        return resp;
    }
    let rest = rest.trim_start_matches('/');
    let prefix = admin_prefix(cfg);
    let view = View::from_target(&req.target);
    if rest.is_empty() {
        return html(admin_index(cfg, index, &prefix, view));
    }
    if rest == "data" {
        return json_ok(&dashboard_json(cfg, index, view));
    }
    if !safe_ticket(rest) {
        return text(404, "not found");
    }
    match load_ticket(&cfg.dir, rest) {
        Some(item) => html(admin_detail(&item, &prefix)),
        None => text(404, "not found"),
    }
}

fn admin_gate(req: &Request, cfg: &Config, state: &Mutex<Limits>) -> Option<Resp> {
    let Some(password) = cfg.admin_password.as_deref() else {
        return Some(text(404, "not found"));
    };
    let ip = client_ip(req);
    let mut st = state.lock().unwrap();
    if st.sessions.holds(req) {
        return None;
    }
    prune(&mut st);
    if over_limit(&st.admin_fail_ip, &ip, cfg.admin_fail_hour) {
        return Some(login_page(cfg, 429, LOCKED));
    }
    match admin_auth(req, password) {
        Auth::Ok => None,
        Auth::Missing => Some(login_page(cfg, 401, "")),
        Auth::Wrong => {
            fail(&mut st, ip);
            Some(login_page(cfg, 401, ""))
        }
    }
}

fn fail(st: &mut Limits, ip: String) {
    st.admin_fail_ip
        .entry(ip)
        .or_default()
        .push(Hit { at: Instant::now() });
}

pub fn handle_login(req: &Request, cfg: &Config, state: &Mutex<Limits>) -> Resp {
    if cross_site(req) {
        return text(403, "origin");
    }
    let Some(password) = cfg.admin_password.as_deref() else {
        return text(404, "not found");
    };
    if req.body.len() > FORM_MAX_BODY {
        return text(413, "too large");
    }
    let body = String::from_utf8_lossy(&req.body);
    let ip = client_ip(req);
    let mut st = state.lock().unwrap();
    prune(&mut st);
    if over_limit(&st.admin_fail_ip, &ip, cfg.admin_fail_hour) {
        return login_page(cfg, 429, LOCKED);
    }
    if !ct_eq(&form_decode(form_field(&body, "password")), password) {
        fail(&mut st, ip);
        return login_page(cfg, 401, "密码错误");
    }
    let Some(token) = st.sessions.open() else {
        return text(500, "session");
    };
    let prefix = admin_prefix(cfg);
    Response::empty(303)
        .header("Location", &format!("{prefix}/"))
        .header("Set-Cookie", &session::cookie(&token, &prefix))
}

pub fn handle_logout(req: &Request, cfg: &Config, state: &Mutex<Limits>) -> Resp {
    if cross_site(req) {
        return text(403, "origin");
    }
    state.lock().unwrap().sessions.close(req);
    let prefix = admin_prefix(cfg);
    Response::empty(303)
        .header("Location", &format!("{prefix}/"))
        .header("Set-Cookie", &session::expired_cookie(&prefix))
}

fn admin_prefix(cfg: &Config) -> String {
    format!("/deviceout-feedback/{}", cfg.admin_path)
}

fn login_page(cfg: &Config, status: u16, error: &str) -> Resp {
    let mut out = page_head("登录 · DeviceOut");
    out.push_str(&format!(
        "<body class=\"center\"><form class=\"login\" method=\"post\" action=\"{}/login\">\
         <h1>DeviceOut</h1>\
         <input type=\"text\" name=\"username\" value=\"admin\" autocomplete=\"username\" hidden>\
         <label for=\"password\">密码</label>\
         <input id=\"password\" type=\"password\" name=\"password\" autocomplete=\"current-password\" required autofocus>\
         <p class=\"error\" role=\"alert\">{}</p>\
         <button type=\"submit\" class=\"primary\">登录</button></form></body></html>",
        esc(&admin_prefix(cfg)),
        esc(error)
    ));
    Response::bytes(status, out.into_bytes(), "text/html; charset=utf-8")
}

fn page_head(title: &str) -> String {
    let mut out = String::with_capacity(48 * 1024);
    out.push_str("<!doctype html><html lang=\"zh-CN\"><head><meta charset=\"utf-8\">");
    out.push_str("<meta name=\"viewport\" content=\"width=device-width,initial-scale=1\">");
    out.push_str(&format!("<title>{}</title><style>", esc(title)));
    out.push_str(assets::css());
    out.push_str("</style></head>");
    out
}

enum Auth {
    Ok,
    Missing,
    Wrong,
}

pub fn handle_admin_handle(req: &Request, cfg: &Config, state: &Mutex<Limits>) -> Resp {
    if cross_site(req) {
        return text(403, "origin");
    }
    if let Some(resp) = admin_gate(req, cfg, state) {
        return resp;
    }
    if req.body.len() > FORM_MAX_BODY {
        return text(413, "too large");
    }
    let body = String::from_utf8_lossy(&req.body);
    let ticket = form_field(&body, "ticket");
    if !valid_ticket_id(ticket) {
        return text(404, "not found");
    }
    let handled = form_field(&body, "handled") == "1";
    let prefix = admin_prefix(cfg);
    match set_handled(&cfg.dir, ticket, handled, now_epoch()) {
        Ok(true) => {
            eprintln!("ticket {ticket} handled={handled}");
            Response::empty(303).header("Location", &format!("{prefix}/"))
        }
        Ok(false) => text(404, "not found"),
        Err(e) => {
            eprintln!("handle ticket {ticket} error: {e}");
            text(500, "store")
        }
    }
}

/// no-referrer 下同源表单的 Origin 也是 null
fn cross_site(req: &Request) -> bool {
    req.header("Sec-Fetch-Site")
        .is_some_and(|site| site != "same-origin")
}

fn form_field<'a>(body: &'a str, key: &str) -> &'a str {
    body.split('&')
        .find_map(|p| p.strip_prefix(&format!("{key}=")))
        .unwrap_or("")
        .trim()
}

pub fn handle_admin_delete(req: &Request, cfg: &Config, state: &Mutex<Limits>) -> Resp {
    if cross_site(req) {
        return text(403, "origin");
    }
    if let Some(resp) = admin_gate(req, cfg, state) {
        return resp;
    }
    let prefix = admin_prefix(cfg);
    if req.body.len() > FORM_MAX_BODY {
        return text(413, "too large");
    }
    let body = String::from_utf8_lossy(&req.body);
    let ticket = form_field(&body, "ticket");
    if !valid_ticket_id(ticket) {
        return text(404, "not found");
    }
    match std::fs::remove_file(cfg.dir.join(format!("{ticket}.json"))) {
        Ok(()) => {
            eprintln!("deleted ticket {ticket}");
            Response::empty(303).header("Location", &format!("{prefix}/"))
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => text(404, "not found"),
        Err(e) => {
            eprintln!("delete ticket {ticket} error: {e}");
            text(500, "store")
        }
    }
}

fn form_decode(value: &str) -> String {
    let bytes = value.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        let hex = (bytes[i] == b'%')
            .then(|| value.get(i + 1..i + 3))
            .flatten()
            .and_then(|h| u8::from_str_radix(h, 16).ok());
        match hex {
            Some(byte) => {
                out.push(byte);
                i += 3;
            }
            None => {
                out.push(if bytes[i] == b'+' { b' ' } else { bytes[i] });
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

pub fn handle_erase(
    req: &Request,
    cfg: &Config,
    state: &Mutex<Limits>,
    index: &Mutex<Index>,
) -> Resp {
    if cross_site(req) {
        return text(403, "origin");
    }
    if let Some(resp) = admin_gate(req, cfg, state) {
        return resp;
    }
    if req.body.len() > FORM_MAX_BODY {
        return text(413, "too large");
    }
    let body = String::from_utf8_lossy(&req.body);
    let id = form_decode(form_field(&body, "id"));
    let id = id.trim();
    if !erase::valid_id(id) {
        return erase_page(cfg, 400, "ID 格式错误");
    }
    let outcome = erase::erase(&cfg.dir, &mut index.lock().unwrap(), id);
    match outcome {
        Ok(erased) if erased.is_empty() => erase_page(cfg, 404, "未找到该 ID 的数据"),
        Ok(erased) => erase_page(
            cfg,
            200,
            &format!(
                "已删除 {} 台设备、{} 条上报、{} 个工单",
                erased.devices, erased.pings, erased.tickets
            ),
        ),
        Err(e) => {
            eprintln!("erase error: {e}");
            erase_page(cfg, 500, "删除未完成，请重试")
        }
    }
}

fn erase_page(cfg: &Config, status: u16, result: &str) -> Resp {
    let mut out = page_head("删除用户数据 · DeviceOut");
    out.push_str(&format!(
        "<body><div class=\"wrap narrow\"><a class=\"back\" href=\"{}/\">返回</a>\
         <h1>删除用户数据</h1><p>{}</p></div></body></html>",
        esc(&admin_prefix(cfg)),
        esc(result)
    ));
    Response::bytes(status, out.into_bytes(), "text/html; charset=utf-8")
}

fn admin_auth(req: &Request, password: &str) -> Auth {
    let Some(header) = header_value(req, "Authorization") else {
        return Auth::Missing;
    };
    let expected = format!("Basic {}", b64(&format!("admin:{password}")));
    if ct_eq(&header, &expected) {
        Auth::Ok
    } else {
        Auth::Wrong
    }
}

fn kind_label(kind: &str) -> &'static str {
    if kind == "feature" {
        "建议"
    } else {
        "问题"
    }
}

fn status_label(handled: bool) -> &'static str {
    if handled {
        "已处理"
    } else {
        "待处理"
    }
}

fn handle_form(prefix: &str, ticket: &str, handled: bool) -> String {
    format!(
        "<form method=\"post\" action=\"{}/handle\">\
         <input type=\"hidden\" name=\"ticket\" value=\"{}\">\
         <input type=\"hidden\" name=\"handled\" value=\"{}\">\
         <button type=\"submit\">{}</button></form>",
        esc(prefix),
        esc(ticket),
        if handled { "0" } else { "1" },
        if handled {
            "标为待处理"
        } else {
            "标为已处理"
        },
    )
}

fn delete_form(prefix: &str, ticket: &str) -> String {
    format!(
        "<form method=\"post\" action=\"{}/delete\" \
         onsubmit=\"return confirm('永久删除工单 {}？\\n删除后无法恢复。')\">\
         <input type=\"hidden\" name=\"ticket\" value=\"{}\">\
         <button type=\"submit\" class=\"danger\">永久删除</button></form>",
        esc(prefix),
        esc(ticket),
        esc(ticket),
    )
}

fn ticket_rows(dir: &Path) -> Vec<serde_json::Value> {
    let mut items: Vec<Stored> = list_tickets(dir)
        .into_iter()
        .filter_map(|name| load_ticket(dir, &name))
        .collect();
    items.sort_by(|a, b| {
        a.handled_at
            .is_some()
            .cmp(&b.handled_at.is_some())
            .then_with(|| ticket_ms(&b.ticket).cmp(&ticket_ms(&a.ticket)))
    });
    items
        .into_iter()
        .map(|item| {
            let preview: String = item.message.chars().take(120).collect();
            serde_json::json!({
                "ticket": item.ticket,
                "kind": kind_label(&item.kind),
                "version": item.version,
                "ts": ticket_ms(&item.ticket),
                "contact": item.contact.unwrap_or_default(),
                "preview": preview,
                "handled": item.handled_at.is_some(),
            })
        })
        .collect()
}

#[derive(Debug, Clone, Copy)]
pub struct View {
    pub offset_min: i32,
    pub window: Window,
}

impl View {
    fn from_target(target: &str) -> Self {
        let query = query_of(target);
        Self {
            offset_min: parse_offset(query_param(query, "tzoff")),
            window: Window::parse(query_param(query, "window")),
        }
    }
}

fn dashboard_json(cfg: &Config, index: &Mutex<Index>, view: View) -> String {
    let stats = {
        let idx = index.lock().unwrap();
        compute_stats(&idx, &cfg.dir, now_epoch(), view.offset_min, view.window)
    };
    serde_json::json!({
        "users": stats.total,
        "online": stats.online,
        "active": stats.active,
        "fresh": stats.fresh,
        "window": view.window.key(),
        "trend": {"labels": stats.trend_labels, "values": stats.trend_values},
        "versions": pairs_json(&stats.versions),
        "locales": pairs_json(&stats.locales),
        "regions": pairs_json(&stats.regions),
        "os": pairs_json(&stats.os),
        "rows": ticket_rows(&cfg.dir),
    })
    .to_string()
}

fn admin_index(cfg: &Config, index: &Mutex<Index>, prefix: &str, view: View) -> String {
    let data = dashboard_json(cfg, index, view).replace('<', "\\u003c");
    let mut out = page_head("DeviceOut");
    out.push_str("<body><div class=\"wrap\"><header class=\"top\"><h1>DeviceOut</h1>");
    out.push_str("<p id=\"sync\" class=\"error\" role=\"status\"></p>");
    out.push_str(
        "<div id=\"range\" class=\"range\" role=\"group\" aria-label=\"时间范围\"></div></header>",
    );
    out.push_str("<main id=\"main\"><section class=\"figures\">");
    for (id, label, cls) in [
        ("n-active", "活跃设备", "lead"),
        ("n-fresh", "新增设备", ""),
        ("n-online", "当前在线", "now"),
        ("n-users", "累计设备", ""),
    ] {
        out.push_str(&format!(
            "<div class=\"figure {cls}\"><div class=\"label\">{label}</div>\
             <div class=\"num\" id=\"{id}\">-</div></div>"
        ));
    }
    out.push_str("</section><section><h2 id=\"trend-title\"></h2>");
    out.push_str("<div class=\"chart\"><canvas id=\"trend\"></canvas></div></section>");
    out.push_str("<section class=\"shares\">");
    for column in [
        &[("版本", "versions"), ("系统", "os")][..],
        &[("语言", "locales")],
        &[("地区", "regions")],
    ] {
        out.push_str("<div>");
        for (title, id) in column {
            out.push_str(&format!(
                "<h2>{title}</h2><ul id=\"{id}\" class=\"share\"></ul>"
            ));
        }
        out.push_str("</div>");
    }
    out.push_str("</section>");
    out.push_str(
        "<section><h2>工单</h2><table><thead><tr><th>内容</th><th>类型</th><th>版本</th>\
         <th>联系方式</th><th>时间</th><th>状态</th></tr></thead>\
         <tbody id=\"tickets\"></tbody></table></section></main>",
    );
    out.push_str(&format!(
        "<footer><label>时区 <select id=\"tz\"></select></label>\
         <details><summary>删除用户数据</summary><form method=\"post\" action=\"{0}/erase\" \
         onsubmit=\"return confirm('永久删除该 ID 的全部数据？\\n删除后无法恢复。')\">\
         <input name=\"id\" aria-label=\"ID\" placeholder=\"统计 ID 或反馈 ID\" autocomplete=\"off\" required>\
         <button type=\"submit\" class=\"danger\">永久删除</button></form></details>\
         <form method=\"post\" action=\"{0}/logout\"><button type=\"submit\">退出登录</button></form>\
         </footer></div>",
        esc(prefix)
    ));
    out.push_str("<script>const PREFIX = ");
    out.push_str(&serde_json::to_string(prefix).unwrap_or_else(|_| "\"\"".into()));
    out.push_str(";const DATA = ");
    out.push_str(&data);
    out.push_str(";</script><script>");
    out.push_str(assets::ts_js());
    out.push_str("</script><script>");
    out.push_str(assets::js());
    out.push_str("</script><script async src=\"https://cdn.jsdelivr.net/npm/chart.js@4\" onload=\"renderTrend(latest)\"></script></body></html>");
    out
}

fn admin_detail(item: &Stored, prefix: &str) -> String {
    let handled = item.handled_at.is_some();
    let or_dash = |value: &str| {
        if value.trim().is_empty() {
            "-".to_string()
        } else {
            esc(value)
        }
    };
    let mut out = page_head(&format!("{} · DeviceOut", item.ticket));
    out.push_str(&format!(
        "<body><div class=\"wrap narrow\"><a class=\"back\" href=\"{}/\">返回</a>\
         <header class=\"top\"><h1>{}</h1><div class=\"actions\">{}{}</div></header><dl class=\"meta\">",
        esc(prefix),
        esc(&item.ticket),
        handle_form(prefix, &item.ticket, handled),
        delete_form(prefix, &item.ticket),
    ));
    out.push_str(&format!(
        "<div><dt>时间</dt><dd class=\"ts\" data-ts=\"{}\">-</dd></div>",
        ticket_ms(&item.ticket)
    ));
    for (name, value) in [
        ("状态", status_label(handled)),
        ("类型", kind_label(&item.kind)),
        ("版本", item.version.as_str()),
        ("联系方式", item.contact.as_deref().unwrap_or_default()),
        ("IP", item.ip.as_str()),
        ("反馈 ID", item.feedback_id.as_str()),
    ] {
        out.push_str(&format!(
            "<div><dt>{name}</dt><dd>{}</dd></div>",
            or_dash(value)
        ));
    }
    out.push_str("</dl>");
    for (title, value) in [("描述", &item.message), ("诊断", &item.diag)] {
        if !value.trim().is_empty() {
            out.push_str(&format!(
                "<section><h2>{title}</h2><pre>{}</pre></section>",
                esc(value)
            ));
        }
    }
    out.push_str("</div><script>");
    out.push_str(assets::ts_js());
    out.push_str("</script></body></html>");
    out
}
