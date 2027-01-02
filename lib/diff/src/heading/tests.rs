use super::{HeadingRule, languages::LANGUAGES};
use crate::{Text, Whitespace, compare, hunks};
use gitgrs_fixture::Fixture;
use pretty_assertions::assert_eq;

/// For each language, lines with the one that heads what follows at the end of the first part.
const SAMPLES: [(&str, &str); 40] = [
    ("ada", "procedure Main is\nbegin"),
    (
        "ada",
        "   function Size (Self : Box) return Integer is\n   begin",
    ),
    // Versions of git differ on whether a brace on the line of the name is shown.
    ("bash", "main()\n{\n\techo 1"),
    ("bash", "function main {\n\techo 1"),
    ("bibtex", "@article{knuth,\n  title = {One},"),
    ("cpp", "int Box::size() const\n{"),
    ("cpp", "class Box : public Base {\npublic:"),
    ("csharp", "    public class Box : Base\n    {"),
    (
        "csharp",
        "        public static int Size(int one)\n        {\n            return one;",
    ),
    ("css", "a.button:hover {\n  color: red;"),
    ("dts", "\tserial@1000 {\n\t\treg = <1>;"),
    ("elixir", "  def size(box) do\n    1"),
    ("elixir", "defmodule Box do\n  @one 1"),
    ("fortran", "      subroutine size(one)\n      integer one"),
    ("fortran", "module box\n  implicit none"),
    ("fountain", "INT. HOUSE - DAY\n\nA man."),
    ("golang", "func (b *Box) Size() int {\n\treturn 1"),
    ("golang", "type Box struct {\n\tsize int"),
    ("html", "<h1>One</h1>\n<p>"),
    ("java", "public class Box extends Base {\n    int one;"),
    (
        "java",
        "    public static int size(Box one) {\n        return 1;",
    ),
    ("kotlin", "class Box(val one: Int) {\n    val two = 2"),
    ("kotlin", "    private fun size(): Int {\n        return 1"),
    ("markdown", "# One\n\nText"),
    ("matlab", "function size = box(one)\n  size = 1;"),
    ("objc", "- (int)size:(Box *)one\n{"),
    ("objc", "@implementation Box\n\n"),
    ("pascal", "procedure Size(one: Integer);\nbegin"),
    ("perl", "sub size {\n\tmy $one = 1;"),
    ("perl", "package Box;\n\n"),
    (
        "php",
        "    public static function size($one) {\n        return 1;",
    ),
    ("php", "final class Box {\n    private $one;"),
    ("python", "class Box:\n    one = 1"),
    ("python", "    async def size(self):\n        one = 1"),
    ("ruby", "  def size(one)\n    one"),
    ("ruby", "class Box < Base\n  ONE = 1"),
    (
        "rust",
        "    pub(crate) unsafe fn size(&self) -> usize {\n        1;",
    ),
    ("rust", "impl<T> Size for Box<T> {\n    const ONE: u8 = 1;"),
    ("scheme", "(define (size one)\n  (let ((two 2))"),
    ("tex", "\\section{One}\nText"),
];

const FILLER: &str = "\n\t\t1\n\t\t2\n\t\t3\n\t\t4\n";

fn heading(rule: &HeadingRule, old: &str, new: &str) -> String {
    let [old, new] = [old, new].map(|text| Text::try_from(text.as_bytes().to_vec()).unwrap());
    let blocks = compare(&old, &new, Whitespace::Compare);
    String::from_utf8(hunks(&old, &blocks, 1, rule)[0].heading.clone()).unwrap()
}

/// What git writes behind the second `@@`.
fn heading_of_git(fixture: &Fixture, old: &str, new: &str) -> String {
    fixture.write("file", old);
    fixture.git(["add", "--all"]);
    fixture.write("file", new);
    let diff = fixture.git(["diff", "--unified=1"]);
    let header = diff.lines().find(|line| line.starts_with("@@")).unwrap();
    let heading = header.splitn(3, "@@").last().unwrap();
    heading.trim().to_owned()
}

#[test]
fn a_heading_is_the_one_of_git() {
    let fixture = Fixture::new();
    for (language, sample) in SAMPLES {
        fixture.write(".gitattributes", format!("file diff={language}\n"));
        let rule = HeadingRule::of_language(language).unwrap();
        let old = format!("{sample}{FILLER}");
        let new = format!("{old}\t\t5\n");
        let expected = heading_of_git(&fixture, &old, &new);
        assert_eq!(heading(&rule, &old, &new), expected, "{language}: {sample}");
        assert_ne!(expected, "", "{language}: {sample}");
    }
}

#[test]
fn every_language_has_a_sample() {
    for (language, _) in LANGUAGES {
        let mut samples = SAMPLES.iter();
        assert!(samples.any(|(name, _)| *name == language), "{language}");
    }
}

#[test]
fn a_configured_rule_has_groups_and_exceptions() {
    let fixture = Fixture::new();
    fixture.write(".gitattributes", "file diff=own\n");
    let old = format!("part one: text\nskip part two: text{FILLER}");
    let new = format!("{old}\t\t5\n");
    for (patterns, expected) in [
        ("part [a-z]+", "part two"),
        ("!^skip\npart ([a-z]+)", "one"),
        ("^nothing", ""),
    ] {
        fixture.git(["config", "diff.own.xfuncname", patterns]);
        assert_eq!(heading_of_git(&fixture, &old, &new), expected, "{patterns}");
        let rule = HeadingRule::parse(patterns).unwrap();
        assert_eq!(heading(&rule, &old, &new), expected, "{patterns}");
    }
    assert!(HeadingRule::parse("(").is_none());
}
