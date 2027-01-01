//! Languages for diagrams and scenarios.

use super::parts::{NUMBER, QUOTES, TEXT};
use crate::language::{Class, Language, Rule};

pub(super) const GHERKIN: Language = Language {
    name: "Gherkin",
    files: "feature",
    ignores_case: false,
    rules: &[
        Rule::Match(Class::Comment, r"^\s*#.*"),
        Rule::region(Class::Text, [r#"^\s*""""#, r#"^\s*""""#], &[GHERKIN_BLANK]),
        Rule::region(Class::Text, [r"^\s*```", r"^\s*```"], &[GHERKIN_BLANK]),
        Rule::Groups(
            &[Class::Keyword, Class::Function],
            r"^\s*((?:Feature|Rule|Background|Scenario Outline|Scenario Template|Scenarios?|Examples?|Business Need|Ability):)(.*)",
        ),
        Rule::Groups(
            &[Class::Keyword],
            r"^\s*((?:Given|When|Then|And|But)\b|\*)\s",
        ),
        Rule::Groups(&[Class::Attribute], r"(?:^|\s)(@[^\s@]+)"),
        Rule::Match(Class::Text, r#""[^"\n]*""#),
        GHERKIN_BLANK,
        NUMBER,
    ],
};

/// What an example fills in.
const GHERKIN_BLANK: Rule = Rule::Match(Class::Variable, r"<[^<>\n]+>");

pub(super) const MERMAID: Language = Language {
    name: "Mermaid",
    files: "mmd mermaid",
    ignores_case: false,
    rules: &[
        Rule::region(Class::Attribute, [r"%%\{", r"\}%%"], &[]),
        Rule::Match(Class::Comment, "%%.*"),
        Rule::region(Class::Text, QUOTES, &[]),
        Rule::Match(Class::Text, r"\|[^|\n]+\|"),
        Rule::Match(
            Class::Keyword,
            r"^\s*(?:graph|flowchart|sequenceDiagram|classDiagram|stateDiagram|erDiagram|gantt|pie|journey|gitGraph|mindmap|timeline|quadrantChart|requirementDiagram|C4\w+)(?:-\w+)?\b",
        ),
        Rule::Match(
            Class::Keyword,
            r"<?<?\|?(?:--+|==+|-\.+-|\.\.+)(?:\|?>>?|[xo]\b|\))?|->>?|-\)|:::",
        ),
        Rule::Groups(
            &[Class::Keyword],
            r"^\s*(accDescr|accTitle|activate|actor|alt|and|autonumber|box|break|branch|checkout|class|classDef|click|commit|create|critical|dateFormat|deactivate|destroy|direction|else|end|link|linkStyle|loop|merge|namespace|note|opt|option|par|participant|rect|section|state|style|subgraph|title)\b",
        ),
        Rule::Match(
            Class::Keyword,
            r"\bnote (?:over|left of|right of)\b|\b(?:TB|TD|BT|LR|RL)\b|\bas\b",
        ),
        Rule::Match(Class::Number, r"#[0-9a-fA-F]{3,8}\b"),
        NUMBER,
    ],
};

pub(super) const PLANTUML: Language = Language {
    name: "PlantUML",
    files: "puml plantuml pu iuml wsd",
    ignores_case: false,
    rules: &[
        Rule::Match(Class::Comment, r"^\s*'.*"),
        Rule::region(Class::Comment, ["/'", "'/"], &[]),
        TEXT,
        Rule::Match(Class::Keyword, r"^\s*[@!][a-z]+\b"),
        Rule::Match(Class::Text, "<<[^<>\n]*>>"),
        Rule::Match(Class::Variable, r"\$\w+"),
        Rule::Match(Class::Number, r"#[A-Za-z0-9]+\b"),
        Rule::Groups(
            &[Class::Keyword],
            r"^\s*(abstract|activate|actor|agent|alt|annotation|archimate|artifact|autonumber|boundary|box|break|caption|card|center|circle|class|cloud|collections|component|control|create|critical|database|deactivate|destroy|else|elseif|end|endif|endlegend|endwhile|entity|enum|file|folder|footer|fork|frame|function|group|header|hexagon|hide|if|interface|json|label|legend|loop|map|namespace|newpage|node|note|object|opt|package|par|participant|partition|person|procedure|queue|rectangle|ref|remove|repeat|return|scale|show|skinparam|split|stack|start|state|static|stop|storage|struct|swimlane|then|title|together|usecase|while|yaml)\b",
        ),
        Rule::Match(
            Class::Keyword,
            r"[<*o|#x\\/]*(?:-+|\.+)(?:\[[^\]\n]*\]|left|right|up|down|[lrud])?(?:-+|\.+)[>*o|#x\\/]*|->>?|<<?-",
        ),
        Rule::Match(
            Class::Keyword,
            r"\bas\b|\b(?:left|right|top|bottom) (?:of|to)\b|\b(?:extends|implements|end note|end legend|end title)\b",
        ),
        NUMBER,
    ],
};
