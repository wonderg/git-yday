use crate::{
    clean, dashboard, integrations,
    options::{Args, Format},
    scan::{label, Repo},
};
use anyhow::{bail, Result};
use std::io::Write;
fn status(r: &Repo) -> String {
    let Some(s) = &r.state else {
        return String::new();
    };
    let mut parts = vec![clean(&s.branch, false)];
    for (n, title) in [
        (s.changes, "changed"),
        (s.ahead, "ahead"),
        (s.behind, "behind"),
        (s.conflicts, "conflicts"),
        (s.stashes, "stashes"),
    ] {
        if n > 0 {
            parts.push(format!("{n} {title}"))
        }
    }
    if s.upstream.is_none() {
        parts.push("no upstream".into())
    }
    parts.join(" · ")
}
pub fn resume_row(r: &Repo, idx: usize) -> String {
    let last = r
        .state
        .as_ref()
        .map(|s| clean(&s.last, false))
        .unwrap_or_default();
    format!("{}. {}   {}   {last}", idx + 1, label(r), status(r))
}
fn standup(repos: &[Repo]) -> String {
    let (mut done, mut pending, mut alerts) = (vec![], vec![], vec![]);
    let (mut add, mut del, mut total) = (0, 0, 0);
    for r in repos {
        let name = label(r);
        let mut seen = std::collections::HashSet::new();
        let mut subjects = vec![];
        for c in &r.commits {
            let subject = clean(&c.subject, false);
            let title = subject
                .strip_prefix("fixup! ")
                .or_else(|| subject.strip_prefix("squash! "))
                .unwrap_or(&subject)
                .trim();
            if seen.insert(title.to_lowercase()) {
                subjects.push(title.to_string())
            }
        }
        total += r.commits.len();
        if let Some(stats) = &r.metrics {
            add += stats.additions;
            del += stats.deletions
        }
        if !subjects.is_empty() {
            if subjects.len() > 1 {
                subjects.retain(|s| {
                    !matches!(
                        s.to_lowercase().as_str(),
                        "wip" | "update" | "fixup" | "oops"
                    )
                })
            }
            if subjects.is_empty() {
                subjects.push("Work in progress".into())
            }
            let extra = subjects.len().saturating_sub(4);
            subjects.truncate(4);
            for item in subjects {
                done.push(format!("{name} · {item}"))
            }
            if extra > 0 {
                done.push(format!("{name} · {extra} more changes"))
            }
        }
        if let Some(s) = &r.state {
            if s.changes + s.ahead + s.stashes > 0 {
                pending.push(format!("{name} · {}", status(r)))
            }
            if s.conflicts + s.behind > 0 {
                alerts.push(format!("{name} · {}", status(r)))
            }
        }
    }
    let mut out = format!(
        "Standup  ·  {}  ·  {total} commits  ·  +{add} −{del}\n",
        chrono::Local::now().format("%a %d %b")
    );
    for (title, items) in [
        ("Committed", done),
        ("In progress", pending),
        ("Needs attention", alerts),
    ] {
        if !items.is_empty() {
            out.push_str(&format!("\n{title}\n"));
            for item in items {
                out.push_str(&format!("- {item}\n"))
            }
        }
    }
    out
}
fn escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}
fn wrap(text: &str, fmt: Format) -> String {
    match fmt{
        Format::Html=>format!("<!doctype html><html lang=\"en\"><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width,initial-scale=1\"><title>git-yday report</title><style>body{{margin:6vw auto;padding:0 6vw;max-width:64rem;background:#101921;color:#e3edf4}}h1{{font:600 1rem system-ui;letter-spacing:.1em;color:#6ce7b6}}pre{{border-top:1px solid #334553;padding-top:2rem;font:1rem/1.75 ui-monospace,monospace;white-space:pre-wrap;overflow-wrap:anywhere}}</style><h1>git-yday</h1><pre>{}</pre></html>\n",escape(text)),
        Format::Slack=>escape(text).replace('@',"@\u{200b}"),
        Format::Discord=>text.replace('@',"@\u{200b}").replace('`',"'"),
        Format::Markdown=>text.lines().map(|l|if let Some(item)=l.strip_prefix("- "){format!("- {}",clean(item,true))}else{clean(l,true)}).collect::<Vec<_>>().join("\n")+"\n",
        _=>text.into()
    }
}
pub fn render(w: &mut impl Write, repos: &[Repo], a: &Args, tty: bool) -> Result<()> {
    if a.preview {
        serde_json::to_writer_pretty(&mut *w, &integrations::subjects(repos))?;
        writeln!(w)?;
        return Ok(());
    }
    let fmt = a.format.unwrap_or(Format::Text);
    if fmt == Format::Json {
        if a.mode == "summarize" {
            serde_json::to_writer_pretty(
                &mut *w,
                &serde_json::json!({"summary":integrations::summarize(repos,a)?}),
            )?
        } else {
            serde_json::to_writer_pretty(&mut *w, repos)?
        }
        writeln!(w)?;
        return Ok(());
    }
    let mut body = match a.mode.as_str() {
        "standup" => standup(repos),
        "resume" => {
            let mut s = String::new();
            for (i, r) in repos.iter().enumerate() {
                s += &format!("{}\n", resume_row(r, i));
                if let Some(state) = &r.state {
                    for b in &state.branches {
                        s += &format!("   {}\n", clean(b, false))
                    }
                }
            }
            s
        }
        "summarize" => integrations::summarize(repos, a)? + "\n",
        "dashboard" => dashboard::overview(repos) + "\n",
        _ => {
            let mut data = vec![];
            crate::plain(&mut data, repos, a, tty)?;
            String::from_utf8(data)?
        }
    };
    if a.github {
        body.push_str("\nGitHub activity\n");
        let mut found = false;
        for r in repos {
            for line in &r.github {
                found = true;
                let l = format!("{} · {}", label(r), clean(line, false));
                body += &format!(
                    "- {}\n",
                    clean(&l, fmt == Format::Markdown && a.mode == "log")
                )
            }
        }
        if !found {
            body.push_str("No matching activity.\n")
        }
    }
    if !(fmt == Format::Markdown && a.mode == "log") {
        body = wrap(&body, fmt)
    }
    if let Some(path) = &a.template {
        let template = std::fs::read_to_string(path)?;
        if !template.contains("{{report}}") {
            bail!("template must include {{{{report}}}}")
        }
        body = template
            .replace(
                "{{date}}",
                &chrono::Local::now().format("%Y-%m-%d").to_string(),
            )
            .replace("{{report}}", &body);
    }
    w.write_all(body.as_bytes())?;
    Ok(())
}
