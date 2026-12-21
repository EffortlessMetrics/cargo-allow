"""Check relative links in tracked root and docs Markdown using standalone rustdoc."""

import posixpath
import re
import subprocess
import tempfile
import unittest
from functools import cache
from html.parser import HTMLParser
from pathlib import Path, PurePosixPath
from urllib.parse import unquote, urlsplit

ROOT = Path(__file__).resolve().parents[1]


class Page(HTMLParser):
    def __init__(self):
        super().__init__()
        self.links = []
        self.anchors = set()
        self.heading = None
        self.permalink = False

    def handle_starttag(self, tag, attrs):
        fields = dict(attrs)
        classes = (fields.get("class") or "").split()
        if re.fullmatch(r"h[1-6]", tag):
            if "title" not in classes:
                self.heading = []
        elif fields.get("id"):
            self.anchors.add(fields["id"])
        if tag == "a" and fields.get("name"):
            self.anchors.add(fields["name"])
        if tag == "a" and self.heading is not None and "doc-anchor" in classes:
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
        # Use visible text and GitHub-style suffixes. rustdoc's own heading
        # IDs can differ, particularly around punctuation and duplicates.
        title = "".join(self.heading).strip().lower()
        stem = re.sub(r"[^\w -]", "", title).replace(" ", "-")
        slug = stem
        number = 0
        while slug in self.anchors:
            number += 1
            slug = f"{stem}-{number}"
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
            url = urlsplit(href)
            if url.scheme or url.netloc or href.startswith("/"):
                continue
            links += 1
            target = source
            if url.path:
                path = posixpath.join(str(source.parent), unquote(url.path))
                target = PurePosixPath(posixpath.normpath(path))
            if target not in files and target not in directories:
                failures.append(f"{source}: {href} -> missing path {target}")
            elif target in files and target.suffix.lower() == ".md" and url.fragment:
                fragments += 1
                if unquote(url.fragment) not in page(target).anchors:
                    failures.append(f"{source}: {href} -> missing anchor in {target}")
    return len(sources), links, fragments, failures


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

    def test_repository(self):
        tracked = subprocess.check_output(["git", "ls-files", "-z"], cwd=ROOT, text=True)
        deleted = subprocess.check_output(
            ["git", "ls-files", "-z", "--deleted"], cwd=ROOT, text=True
        )
        paths = set(tracked.split("\0")) - set(deleted.split("\0"))
        files = {PurePosixPath(p) for p in paths}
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
