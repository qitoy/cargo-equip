//! A minimal subset of [Cargo's package ID specifications](https://doc.rust-lang.org/cargo/reference/pkgid-spec.html).
//!
//! Accepted forms:
//!
//! - `{name}`
//! - `{name}:{version}` / `{name}@{version}`
//! - `{url}#{name}`, `{url}#{version}`, `{url}#{name}:{version}` / `{url}#{name}@{version}`

use anyhow::{bail, Context as _};
use cargo_metadata as cm;
use semver::Version;
use std::str::FromStr;

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct PkgSpec {
    name: String,
    version: Option<Version>,
    url: Option<String>,
}

impl PkgSpec {
    pub(crate) fn matches(&self, package: &cm::Package) -> bool {
        if self.name != package.name {
            return false;
        }
        if let Some(version) = &self.version {
            if *version != package.version {
                return false;
            }
        }
        let Some(spec_url) = &self.url else {
            return true;
        };
        let Some(source) = &package.source else {
            return false;
        };
        // e.g. `registry+https://github.com/rust-lang/crates.io-index`,
        //      `git+https://github.com/foo/bar?branch=main#0123abcd`
        let mut url = &*source.repr;
        if let Some(i) = url.find('+') {
            url = &url[i + 1..];
        }
        if let Some(i) = url.rfind('#') {
            url = &url[..i];
        }
        if let Some(i) = url.rfind('?') {
            url = &url[..i];
        }
        spec_url == url
    }
}

impl FromStr for PkgSpec {
    type Err = anyhow::Error;

    fn from_str(s: &str) -> anyhow::Result<Self> {
        let (url, name_and_version) = match s.split_once('#') {
            Some((url, rest)) => (Some(url), rest),
            None => (None, s),
        };

        if let Some(url) = url {
            if !url.contains("://") {
                bail!("invalid package ID specification `{s}`: missing URL scheme");
            }
        }

        let (name, version) = match name_and_version.split_once([':', '@']) {
            Some((name, version)) => (name.to_owned(), Some(version)),
            None if url.is_some() && name_and_version.starts_with(|c: char| c.is_ascii_digit()) => {
                // `{url}#{version}`: take the name from the last path segment.
                let name = url
                    .and_then(|url| url.trim_end_matches('/').rsplit('/').next())
                    .unwrap_or_default()
                    .to_owned();
                (name, Some(name_and_version))
            }
            None => (name_and_version.to_owned(), None),
        };

        if name.is_empty()
            || !name
                .chars()
                .all(|c| c == '-' || c == '_' || c.is_ascii_alphanumeric())
        {
            bail!("invalid package ID specification `{s}`: invalid package name `{name}`");
        }

        let version = version
            .map(|v| {
                v.parse()
                    .with_context(|| format!("invalid package ID specification `{s}`"))
            })
            .transpose()?;

        Ok(Self {
            name,
            version,
            url: url.map(ToOwned::to_owned),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::PkgSpec;

    fn spec(name: &str, version: Option<&str>, url: Option<&str>) -> PkgSpec {
        PkgSpec {
            name: name.to_owned(),
            version: version.map(|v| v.parse().unwrap()),
            url: url.map(ToOwned::to_owned),
        }
    }

    const INDEX: &str = "https://github.com/rust-lang/crates.io-index";

    #[test]
    fn parse() {
        assert_eq!(spec("foo", None, None), "foo".parse().unwrap());
        assert_eq!(
            spec("foo-bar", Some("1.2.3"), None),
            "foo-bar:1.2.3".parse().unwrap()
        );
        assert_eq!(
            spec("foo", Some("1.2.3"), None),
            "foo@1.2.3".parse().unwrap()
        );
        assert_eq!(
            spec("ac-library-rs", Some("0.2.0"), Some(INDEX)),
            format!("{INDEX}#ac-library-rs:0.2.0").parse().unwrap(),
        );
        assert_eq!(
            spec("bar", Some("0.1.0"), Some("https://github.com/foo/bar")),
            "https://github.com/foo/bar#0.1.0".parse().unwrap(),
        );
        assert!("".parse::<PkgSpec>().is_err());
        assert!("foo:bar".parse::<PkgSpec>().is_err());
        assert!("github.com/foo#bar".parse::<PkgSpec>().is_err());
    }
}
