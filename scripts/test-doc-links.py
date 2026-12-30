"""Check relative links in tracked root and docs Markdown using standalone rustdoc."""

import os
import posixpath
import re
import subprocess
import tempfile
import unicodedata
import unittest
from functools import cache
from html.parser import HTMLParser
from pathlib import Path, PurePosixPath
from unittest.mock import patch
from urllib.parse import unquote, urlsplit

ROOT = Path(__file__).resolve().parents[1]


class Page(HTMLParser):
    def __init__(self):
        super().__init__()
        self.links = []
        self.anchors = set()
        self.slugs = set()
        self.heading_id = None
        self.heading = None
        self.permalink = False

    def handle_starttag(self, tag, attrs):
        fields = dict(attrs)
        classes = (fields.get("class") or "").split()
        if re.fullmatch(r"h[1-6]", tag):
            if "title" not in classes or fields.get("id"):
                self.heading = []
                self.heading_id = fields.get("id")
        elif fields.get("id"):
            self.anchors.add(fields["id"])
        if tag == "a" and fields.get("name"):
            self.anchors.add(fields["name"])
        if (
            tag == "a" and "doc-anchor" in classes and self.heading_id is not None
            and (fields.get("href") or "").startswith("#")
            and unquote(fields["href"][1:]) == self.heading_id
        ):
            # rustdoc adds both the heading ID and this permalink.
            self.heading_id = None
            self.permalink = True
            return
        if tag in ("a", "img"):
            target = fields.get("href" if tag == "a" else "src")
            if target:
                self.links.append(target)

    def handle_data(self, data):
        if self.heading is not None and not self.permalink:
            self.heading.append(data)

    def handle_endtag(self, tag):
        if tag == "a":
            self.permalink = False
        if self.heading is None or not re.fullmatch(r"h[1-6]", tag):
            return
        # Keep authored IDs separate so they don't consume duplicate suffixes.
        if self.heading_id:
            self.anchors.add(self.heading_id)
        self.heading_id = None
        title = "".join(self.heading).strip().lower()
        stem = "".join(
            c for c in title
            if c.isalnum() or c in "_- " or unicodedata.category(c).startswith("M")
        ).replace(" ", "-")
        slug = stem
        number = 0
        while slug in self.slugs:
            number += 1
            slug = f"{stem}-{number}"
        self.slugs.add(slug)
        self.anchors.add(slug)
        self.heading = None


def render(markdown):
    # The extra title keeps the first line in the Markdown body. Normalize
    # trailing fence padding for rustdoc versions that accept spaces only.
    markdown = re.sub(r"^([ \t>]*(?:`{3,}|~{3,}))[ \t]+$", r"\1", markdown, flags=re.M)
    with tempfile.TemporaryDirectory() as directory:
        source = Path(directory) / "page.md"
        source.write_text("% Links\n\n" + markdown, encoding="utf-8")
        subprocess.run(
            ["rustdoc", "--markdown-no-toc", "-o", directory, str(source)],
            check=True,
        )
        page = Page()
        page.feed(source.with_suffix(".html").read_text(encoding="utf-8"))
        page.close()
        return page


def check(files, read):
    @cache
    def page(path):
        return render(read(path))

    sources = sorted(
        p for p in files
        if p.suffix.lower() == ".md" and (len(p.parts) == 1 or p.parts[0] == "docs")
    )
    directories = {parent for path in files for parent in path.parents}
    failures = []
    links = fragments = 0
    for source in sources:
        for href in page(source).links:
            try:
                url = urlsplit(href)
            except ValueError:
                # A malformed host (for example an unmatched IPv6 bracket)
                # is still outside this relative-link check.
                continue
            if url.scheme or url.netloc or href.startswith("/"):
                continue
            links += 1
            target = source
            decoded = unquote(url.path)
            if decoded:
                path = posixpath.join(str(source.parent), decoded)
                target = PurePosixPath(posixpath.normpath(path))
            if target not in files and target not in directories:
                failures.append(f"{source}: {href} -> missing path {target}")
            elif target in files and decoded.endswith(("/", "/.", "/..")):
                # Normalization drops the directory requirement of these suffixes.
                failures.append(f"{source}: {href} -> {target} is not a directory")
            elif target in files and target.suffix.lower() == ".md" and url.fragment:
                fragments += 1
                if unquote(url.fragment) not in page(target).anchors:
                    failures.append(f"{source}: {href} -> missing anchor in {target}")
    return len(sources), links, fragments, failures


def git_paths(data):
    # Git delimits raw file names with NUL. An unrelated binary path must
    # neither abort the scan nor turn a carriage return into a newline.
    return {PurePosixPath(p) for p in data.decode("utf-8", "surrogateescape").split("\0") if p}


def checkout_env():
    # A hook can export an unrelated repository or temporary index. cwd alone
    # does not stop ls-files from silently omitting pages in this checkout.
    env = {k: v for k, v in os.environ.items() if not k.upper().startswith("GIT_")}
    env.update(GIT_CONFIG_NOSYSTEM="1", GIT_CONFIG_GLOBAL=os.devnull)
    return env


def tracked_files(root):
    command = ["git", "ls-files", "-z"]
    env = checkout_env()
    tracked = git_paths(subprocess.check_output(command, cwd=root, env=env))
    deleted = git_paths(subprocess.check_output([*command, "--deleted"], cwd=root, env=env))
    return tracked - deleted


class DocLinks(unittest.TestCase):
    def test_rendered_links(self):
        docs = {
            PurePosixPath("README.md"): """
[Guide][g] and [second](docs/the%20guide.md#two-words-1).
![image](docs/image.svg) [directory](docs/) [site](https://example.org/)
<!-- [ignore](absent) -->
`[inline](absent)`
~~~markdown
[example](absent)
~~~\t
[missing](docs/missing.md)

[g]: docs/the%20guide.md?plain=1#two-words
""",
            PurePosixPath("docs/the guide.md"): """
# Two `words`!
# Two words
[up](../README.md) [here](#two-words) [bad](#two-words-2)
[escape](../../README.md)
""",
            PurePosixPath("docs/image.svg"): "",
        }
        pages, links, fragments, failures = check(docs, docs.__getitem__)
        self.assertEqual((pages, links, fragments), (2, 9, 4))
        self.assertEqual(failures, [
            "README.md: docs/missing.md -> missing path docs/missing.md",
            "docs/the guide.md: #two-words-2 -> missing anchor in docs/the guide.md",
            "docs/the guide.md: ../../README.md -> missing path ../README.md",
        ])

    def test_trailing_slash_requires_a_directory(self):
        docs = {
            PurePosixPath("README.md"): """
# Start

![image](docs/image.svg) [directory](docs/) [encoded](docs%2F)
![bad image](docs/image.svg/) [bad link](docs/image.svg%2F?raw=1)
[dot](docs/image.svg/.) [directory dot](docs/.)
[parent](docs/image.svg/child/..) [bad fragment](README.md/#start)
""",
            PurePosixPath("docs/image.svg"): "",
        }
        self.assertEqual(check(docs, docs.__getitem__), (1, 9, 0, [
            "README.md: docs/image.svg/ -> docs/image.svg is not a directory",
            "README.md: docs/image.svg%2F?raw=1 -> docs/image.svg is not a directory",
            "README.md: docs/image.svg/. -> docs/image.svg is not a directory",
            "README.md: docs/image.svg/child/.. -> docs/image.svg is not a directory",
            "README.md: README.md/#start -> README.md is not a directory",
        ]))

    def test_authored_heading_and_combining_marks(self):
        docs = {
            PurePosixPath("README.md"): """
<h2 id="compat">Compatibility</h2>

# Cafe\u0301
## \u0915\u093e

[compat](#compat) [accent](#cafe%CC%81) [vowel](#%E0%A4%95%E0%A4%BE)
[missing accent](#cafe)
"""
        }
        self.assertEqual(check(docs, docs.__getitem__), (1, 4, 4, [
            "README.md: #cafe -> missing anchor in README.md",
        ]))

    def test_empty_heading_does_not_add_a_link(self):
        # Keep the author's link, even when the empty heading has the same href.
        page = render("#\n\n[back to top](#)\n")
        self.assertEqual(page.links, ["#"])

    def test_git_paths_preserve_filename_bytes(self):
        files = git_paths(b"README.md\0asset-\xff\0a\rb\0")
        self.assertEqual(
            {str(path).encode("utf-8", "surrogateescape") for path in files},
            {b"README.md", b"asset-\xff", b"a\rb"},
        )

    def test_external_host_does_not_hide_a_missing_local_link(self):
        markdown = '<a href="//[invalid">external</a>\n\n[guide](missing.md)'
        files = {PurePosixPath("README.md"): markdown}
        self.assertEqual(check(files, files.__getitem__), (1, 1, 0, [
            "README.md: missing.md -> missing path missing.md",
        ]))

    def test_permalinks_and_duplicate_suffixes(self):
        page = Page()
        page.feed("""
<h2 id="rustdoc-only"><a class="doc-anchor" href="#rustdoc-only">§</a>Release?</h2>
<h3 class="title" id="custom"><a class="doc-anchor" href="guide.md">Visible</a></h3>
<a name="second"></a>
<h2>Second</h2>
<h2>Second</h2>
""")
        page.close()
        self.assertEqual(page.links, ["guide.md"])
        self.assertEqual(page.anchors, {"release", "custom", "visible", "second", "second-1"})

    def test_foreign_git_index_cannot_hide_a_page(self):
        with tempfile.TemporaryDirectory() as tmp:
            target = Path(tmp) / "docs checkout"
            caller = Path(tmp) / "caller"
            for repo in (target, caller):
                repo.mkdir()
                subprocess.run(["git", "init", "-q"], cwd=repo, env=checkout_env(), check=True)
                (repo / "README.md").write_text("Read me", encoding="utf-8")
                if repo == target:
                    (repo / "guide.md").write_text("[link](missing)", encoding="utf-8")
                subprocess.run(["git", "add", "."], cwd=repo, env=checkout_env(), check=True)

            index = caller / ".git" / "index"
            before = index.read_bytes()
            for variables in [
                {"GIT_INDEX_FILE": str(index)},
                {"GIT_DIR": str(caller / ".git"), "GIT_WORK_TREE": str(caller)},
            ]:
                with self.subTest(variables=variables), patch.dict(os.environ, variables):
                    self.assertIn(PurePosixPath("guide.md"), tracked_files(target))
                    self.assertEqual(index.read_bytes(), before)

    def test_repository(self):
        files = tracked_files(ROOT)
        self.assertIn(PurePosixPath("README.md"), files)

        def read(path):
            source = ROOT / path
            self.assertEqual(source.resolve(), source, f"unexpected symlink in {path}")
            return source.read_text(encoding="utf-8")

        pages, links, fragments, failures = check(files, read)
        print(f"Checked {pages} pages, {links} relative links, {fragments} Markdown fragments")
        if failures:
            self.fail("\n" + "\n".join(failures))


if __name__ == "__main__":
    unittest.main()
