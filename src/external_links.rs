//! Decides what happens to links that leave the Control Panel window.

use std::ptr::null_mut;

use windows_sys::Win32::UI::Shell::ShellExecuteW;
use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

use crate::win_util::to_wide_null;

/// Where a new-window request from the Control Panel WebView goes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NewWindowTarget {
    /// Open in the user's default browser.
    Browser,
    /// Keep as a WebView popup: checkout windows report back to the form that opened them.
    PaymentPopup,
    Blocked,
}

/// Returns the lowercase host of a well-formed `https://` URL.
fn https_host(url: &str) -> Option<String> {
    if url
        .chars()
        .any(|c| c.is_control() || c.is_whitespace() || matches!(c, '\\' | '"'))
    {
        return None;
    }
    let rest = url.strip_prefix("https://")?;
    let authority = rest.split(['/', '?', '#']).next()?;
    if authority.contains('@') {
        return None;
    }
    let host = authority.split(':').next()?;
    (!host.is_empty()).then(|| host.to_ascii_lowercase())
}

fn is_host_or_subdomain(host: &str, domain: &str) -> bool {
    host.strip_suffix(domain)
        .is_some_and(|prefix| prefix.is_empty() || prefix.ends_with('.'))
}

pub fn is_kofi(url: &str) -> bool {
    https_host(url).is_some_and(|host| is_host_or_subdomain(&host, "ko-fi.com"))
}

pub fn classify(url: &str) -> NewWindowTarget {
    // Checkout scripts open a blank window first and then point it at the payment page.
    if url == "about:blank" {
        return NewWindowTarget::PaymentPopup;
    }
    match https_host(url) {
        Some(host)
            if ["paypal.com", "stripe.com"]
                .iter()
                .any(|domain| is_host_or_subdomain(&host, domain)) =>
        {
            NewWindowTarget::PaymentPopup
        }
        Some(_) => NewWindowTarget::Browser,
        None => NewWindowTarget::Blocked,
    }
}

/// Opens an `https://` link in the user's default browser. Anything else is refused.
pub fn open_in_browser(url: &str) -> Result<(), String> {
    if https_host(url).is_none() {
        return Err("Refused to open a link that is not a plain https:// address".into());
    }
    let op_w = to_wide_null("open");
    let url_w = to_wide_null(url);
    let rc = unsafe {
        ShellExecuteW(
            null_mut(),
            op_w.as_ptr(),
            url_w.as_ptr(),
            null_mut(),
            null_mut(),
            SW_SHOWNORMAL,
        )
    } as isize;
    if rc <= 32 {
        return Err(format!("ShellExecuteW failed opening a link (code {rc})"));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn web_links_open_in_the_browser_and_checkout_stays_in_a_popup() {
        for url in [
            "https://ko-fi.com/dvortsis",
            "https://github.com/dvortsis/ctrl-dark",
            "https://notpaypal.com/",
            "https://paypal.com.example.org/",
        ] {
            assert_eq!(classify(url), NewWindowTarget::Browser, "{url}");
        }
        for url in ["about:blank", "https://www.paypal.com/checkoutnow?token=1"] {
            assert_eq!(classify(url), NewWindowTarget::PaymentPopup, "{url}");
        }
    }

    #[test]
    fn unsafe_links_are_blocked() {
        for url in [
            "",
            "http://ko-fi.com/",
            "file:///C:/Windows/System32/calc.exe",
            "calc.exe",
            "ms-settings:display",
            "https://",
            "https://ko-fi.com@evil.example/",
            "https://ko-fi.com/ \" --flag",
        ] {
            assert_eq!(classify(url), NewWindowTarget::Blocked, "{url}");
            assert!(open_in_browser(url).is_err(), "{url}");
        }
    }

    #[test]
    fn only_kofi_hosts_count_as_kofi() {
        assert!(is_kofi("https://ko-fi.com/dvortsis"));
        assert!(is_kofi("https://www.ko-fi.com/"));
        assert!(!is_kofi("https://notko-fi.com/"));
        assert!(!is_kofi("https://ko-fi.com.evil.example/"));
    }
}
