// SPDX-License-Identifier: Apache-2.0
//! The first page as it was last seen. A phone shows it at once at the next start, until the page
//! itself is there a moment later, so that nobody looks at an empty page.

use crate::{
    model::{day_name, App, Screen},
    run, system,
};
use chrono::{DateTime, FixedOffset, Local};
use dioxus::prelude::*;
use paceborne_store::people;
use paceborne_words::value;
use std::path::Path;

pub const FILE: &str = "first-page.html";
const VERSION: &str = crate::VERSION;
/// A page of this age needs no word about it.
const NEW: chrono::Duration = chrono::Duration::minutes(15);

/// Goes away in the same moment in which the page itself comes, so nothing flickers or moves twice.
const SWAP: &str = "<script>new MutationObserver((_, watch) => {
  const main = document.getElementById('main');
  if (!main.firstElementChild) return;
  watch.disconnect();
  const screen = main.querySelector('.screen');
  if (screen) screen.style.animation = 'none';
  document.getElementById('before')?.remove();
}).observe(document.getElementById('main'), { childList: true, subtree: true });</script>";

/// What is on the page now, without what cannot be kept as text.
const LOOK: &str = "const page = document.getElementById('main').cloneNode(true);
  for (const one of page.querySelectorAll('script, iframe, video, audio, .toast, .shade')) one.remove();
  // Advice holds for the values it was made from, so only its place is kept.
  for (const one of page.querySelectorAll('.advice')) { one.replaceChildren(); one.classList.add('is-coming'); }
  return page.querySelector('.shell .screen') ? page.innerHTML : '';";

/// The page of the app with the kept one in it.
pub fn into_index(index: &str, dir: &Path) -> String {
    let kept = std::fs::read_to_string(dir.join(FILE)).unwrap_or_default();
    match read(&kept) {
        Some((at, page)) => with(index, &sign(at), page),
        None => index.into(),
    }
}

fn read(kept: &str) -> Option<(DateTime<FixedOffset>, &str)> {
    let (head, page) = kept.split_once('\n')?;
    // The page of another version may have other tabs.
    let at = head.strip_suffix(VERSION)?;
    // Own pages have no scripts, so one with a script was not written here.
    if page.is_empty() || page.contains("<script") {
        return None;
    }
    Some((DateTime::parse_from_rfc3339(at.trim_end()).ok()?, page))
}

/// Values that are not from just now say when they were seen.
fn sign(at: DateTime<FixedOffset>) -> String {
    if (Local::now().fixed_offset() - at).abs() < NEW {
        return String::new();
    }
    let day = match at.date_naive() {
        day if day == Local::now().date_naive() => String::new(),
        day => format!("{}, ", value(&day_name(day))),
    };
    format!("<p class=\"before-sign\">{day}{}</p>", at.format("%H:%M"))
}

fn with(index: &str, sign: &str, page: &str) -> String {
    let main = "<div id=\"main\"></div>";
    index.replace(main, &format!("<div id=\"before\" inert aria-hidden=\"true\">{page}{sign}</div>{main}{SWAP}"))
}

pub fn forget(dir: &Path) {
    let _ = std::fs::remove_file(dir.join(FILE));
}

/// Keeps the page when the app is left, and once when the first one is complete.
pub fn follow(app: App) {
    if !system::IS_PHONE || *app.sample.peek() {
        return;
    }
    use_effect(move || {
        if app.profile.read().lock {
            forget(&app.dir());
        } else if !*app.awake.read() {
            spawn(keep(app));
        }
    });
    use_future(move || async move {
        tokio::time::sleep(std::time::Duration::from_secs(10)).await;
        keep(app).await;
    });
}

async fn keep(app: App) {
    let plain = || {
        let profile = app.profile.peek();
        app.path.peek().as_slice() == [Screen::Today]
            && profile.welcomed
            && !profile.lock
            && !run::is_on(&app.live.peek())
            && !run::is_waiting(app)
    };
    if !plain() {
        return;
    }
    // A page that sleeps answers only when it wakes, with what it showed before.
    let at = Local::now().to_rfc3339();
    let Ok(page) = document::eval(LOOK).join::<String>().await else { return };
    if page.is_empty() || !plain() {
        return;
    }
    let (dir, text) = (app.dir(), format!("{at} {VERSION}\n{page}"));
    let Ok(who) = people::now(&dir) else { return };
    let _ = tokio::task::spawn_blocking(move || {
        let _one = people::stay();
        if !people::now(&dir).is_ok_and(|now| now == who) {
            return Ok(());
        }
        let part = dir.join("first-page.part");
        std::fs::write(&part, text).and_then(|()| std::fs::rename(&part, dir.join(FILE)))
    })
    .await;
}

#[cfg(test)]
mod tests {
    use super::*;

    const INDEX: &str = "<body><div id=\"main\"></div></body>";

    #[test]
    fn the_kept_page_stands_before_the_real_one() {
        let at = Local::now().to_rfc3339();
        let kept = format!("{at} {VERSION}\n<p>7,412 steps</p>");
        let (at, page) = read(&kept).unwrap();
        let index = with(INDEX, &sign(at), page);
        assert!(index.starts_with("<body><div id=\"before\" inert aria-hidden=\"true\"><p>7,412 steps</p></div><div id=\"main\"></div><script>"));
        assert!(index.ends_with("</script></body>"));
    }

    #[test]
    fn old_values_say_so() {
        let at = (Local::now() - chrono::Duration::days(1)).fixed_offset();
        assert!(sign(at).contains("Yesterday, "));
        assert_eq!(sign(Local::now().fixed_offset()), "");
        let noon = Local::now().date_naive().and_hms_opt(12, 0, 0).unwrap().and_local_timezone(Local).unwrap();
        if (Local::now() - noon).abs() > NEW {
            assert_eq!(sign(noon.fixed_offset()), "<p class=\"before-sign\">12:00</p>");
        }
    }

    #[test]
    fn a_broken_file_leaves_the_page_as_it_is() {
        for kept in
            ["", "no date\n<p>a</p>", "2026-12-31T20:00:00+00:00\n", "2026-12-31T20:00:00+00:00\n<script>a</script>"]
        {
            assert!(read(kept).is_none(), "{kept}");
        }
        let at = "2026-12-31T20:00:00+00:00";
        assert!(read(&format!("{at} {VERSION}\n<p>a</p>")).is_some());
        for other in
            [format!("{at}\n<p>a</p>"), format!("{at} 0.0.1-old\n<p>a</p>"), format!("{at} {VERSION}\n<script>a")]
        {
            assert!(read(&other).is_none(), "{other}");
        }
        let dir = std::env::temp_dir().join("paceborne-no-such-folder");
        assert_eq!(into_index(INDEX, &dir), INDEX);
    }

    #[test]
    fn a_page_is_kept_and_forgotten() {
        let dir = std::env::temp_dir().join(format!("paceborne-before-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join(FILE), format!("{} {VERSION}\n<b>word</b>", Local::now().to_rfc3339())).unwrap();
        assert!(into_index(INDEX, &dir).contains("<b>word</b>"));
        forget(&dir);
        assert_eq!(into_index(INDEX, &dir), INDEX);
        let _ = std::fs::remove_dir_all(dir);
    }
}
