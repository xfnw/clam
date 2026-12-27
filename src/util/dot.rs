use crate::{
    RepoArgs,
    helpers::{URL_PATH_UNSAFE, org_urls},
    util::map_files,
};
use git2::{Commit, Repository};
use orgize::Org;
use percent_encoding::{AsciiSet, percent_decode_str, percent_encode, utf8_percent_encode};
use std::{
    borrow::Cow,
    fmt::{self, Write},
};
use url::{Position, Url};

struct DotEscape<'a>(&'a str);

impl fmt::Display for DotEscape<'_> {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_char('"')?;
        for c in self.0.chars() {
            match c {
                '\\' => f.write_str("\\\\")?,
                '"' => f.write_str("\\\"")?,
                '\n' => f.write_str("\\n")?,
                '\r' => f.write_str("\\r")?,
                a => f.write_char(a)?,
            }
        }
        f.write_char('"')
    }
}

fn normalize_path(url: &mut Url) {
    // Decode one segment at a time so %2F never becomes a directory boundary.
    const SEGMENT_UNSAFE: &AsciiSet = &URL_PATH_UNSAFE.add(b'/');
    let Some(segments) = url.path_segments() else {
        return;
    };
    let mut path = String::new();
    for segment in segments {
        path.push('/');
        let bytes: Cow<'_, [u8]> = percent_decode_str(segment).into();
        path.extend(percent_encode(&bytes, SEGMENT_UNSAFE));
    }
    if path != url.path() {
        url.set_path(&path);
    }
}

fn eat_file_index(url: &mut Url) {
    let Some("index.org") = url.path_segments().and_then(|mut i| i.next_back()) else {
        return;
    };
    let Ok(mut segments) = url.path_segments_mut() else {
        return;
    };
    segments.pop().push("");
}

pub fn print_dot(repo: &Repository, commit: &Commit, args: &RepoArgs) {
    let mut root = Url::parse(args.url.as_deref().unwrap_or("file:///"))
        .expect("you should pass a valid url to the url option");
    normalize_path(&mut root);

    println!(
        r"digraph L {{
node [color=gray];
rankdir=LR;"
    );

    map_files(repo, commit, |mut name, blob| {
        let is_org = name
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("org"));
        if args.url.is_some() && is_org {
            name.set_extension(args.format.to_ext());
        }
        // A filename can contain literal percent signs or look like a URL scheme.
        let path = utf8_percent_encode(name.to_str().unwrap(), URL_PATH_UNSAFE);
        let mut base = root
            .join(&format!("./{path}"))
            .expect("current path should parse as a url path");
        eat_file_index(&mut base);
        let from = DotEscape(base.as_str());

        print!("{from} [color=black");
        if args.url.is_some() {
            print!(";URL={}", DotEscape(base.as_str()));
        }
        println!("];");

        if !is_org {
            return;
        }
        let Ok(fstr) = str::from_utf8(blob.content()) else {
            return;
        };
        let res = Org::parse(fstr);
        org_urls(&res, &base, |mut url| {
            if url.scheme() == "abbr" {
                return;
            }
            url.set_fragment(None);
            if url[..Position::BeforePath] == root[..Position::BeforePath] {
                normalize_path(&mut url);
            }
            if args.url.is_some()
                && url.as_str().starts_with(root.as_str())
                && let Some((pre, ext)) = url.path().rsplit_once('.')
                && ext.eq_ignore_ascii_case("org")
            {
                url.set_path(&format!("{pre}.{}", args.format.to_ext()));
            }
            eat_file_index(&mut url);
            println!("{from} -> {};", DotEscape(url.as_str()));
        });
    })
    .unwrap();

    println!("}}");
}

#[test]
fn normalize_escaped_page_names() {
    let mut url = Url::parse("file:///%6Eotes/caf%c3%a9%28a%29%2Eorg").unwrap();
    normalize_path(&mut url);
    assert_eq!(url.as_str(), "file:///notes/caf%C3%A9(a).org");
}

#[test]
fn keep_escaped_separators_and_literal_percent() {
    let mut url = Url::parse("file:///a%2fb%3fc%23%252F.org?draft=%41").unwrap();
    normalize_path(&mut url);
    assert_eq!(url.as_str(), "file:///a%2Fb%3Fc%23%252F.org?draft=%41");
}
