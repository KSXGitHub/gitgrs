use super::{Class, Language, Region, Rule};
use serde::{
    Deserialize,
    de::value::{Error as ReferenceError, MapAccessDeserializer, MapDeserializer},
};
use std::{collections::HashMap, error::Error, iter};
use syntect::parsing::{
    ClearAmount, Scope, SyntaxSet, SyntaxSetBuilder,
    syntax_definition::{
        Context, ContextReference, MatchOperation, MatchPattern, Pattern, SyntaxDefinition,
    },
};

/// The context that `syntect` begins a file with.
const START: &str = "__start";

type Built<Value> = Result<Value, Box<dyn Error + Send + Sync>>;

/// Collects the contexts of a syntax, one for the language and one for every region.
struct Builder {
    contexts: HashMap<String, Context>,
    /// What every pattern starts with.
    flags: &'static str,
}

/// The region whose inside is being built.
#[derive(Clone, Copy)]
struct Around<'name> {
    region: &'static Region,
    context: &'name str,
}

impl Language {
    /// The syntax of the language, in a set without any other. Nothing here checks the
    /// patterns: `syntect` compiles one when a line needs it, and panics where it cannot.
    pub(crate) fn syntax_set(&self) -> Built<SyntaxSet> {
        let mut builder = Builder {
            contexts: HashMap::new(),
            flags: if self.ignores_case { "(?i)" } else { "" },
        };
        let mut start = Context::new(false);
        start.meta_content_scope = vec![Scope::new("source")?];
        start.patterns = builder.patterns(self.rules, None)?;
        builder.contexts.insert(START.to_owned(), start);
        let mut set = SyntaxSetBuilder::new();
        set.add(SyntaxDefinition {
            name: self.name.to_owned(),
            file_extensions: Vec::new(),
            scope: Scope::new("source")?,
            first_line_match: None,
            hidden: false,
            variables: HashMap::new(),
            contexts: builder.contexts,
        });
        Ok(set.build())
    }
}

impl Builder {
    fn patterns(
        &mut self,
        rules: &'static [Rule],
        around: Option<Around<'_>>,
    ) -> Built<Vec<Pattern>> {
        let mut patterns = Vec::new();
        for rule in rules {
            match rule {
                Rule::Words(class, words) => {
                    let words: Vec<_> = words.split_whitespace().collect();
                    let pattern = format!(r"\b(?:{})\b", words.join("|"));
                    patterns.push(self.matching(&pattern, *class, &[], MatchOperation::None)?);
                }
                Rule::Match(class, pattern) => {
                    patterns.push(self.matching(pattern, *class, &[], MatchOperation::None)?);
                }
                Rule::Groups(classes, pattern) => {
                    let none = MatchOperation::None;
                    patterns.push(self.matching(pattern, Class::Plain, classes, none)?);
                }
                Rule::Region(region) => patterns.push(self.region(region)?),
                Rule::All(rules) => patterns.extend(self.patterns(rules, around)?),
                Rule::Language => patterns.push(Pattern::Include(reference(START)?)),
                Rule::Itself => {
                    let opening = around.map(|around| self.opening(around)).transpose()?;
                    patterns.extend(opening);
                }
            }
        }
        Ok(patterns)
    }

    /// Add the context of a region, and return the pattern that enters it.
    fn region(&mut self, region: &'static Region) -> Built<Pattern> {
        let name = format!("region {}", self.contexts.len());
        // Reserves the name for the regions inside.
        self.contexts.insert(name.clone(), Context::new(false));
        let around = Around {
            region,
            context: &name,
        };
        let mut context = Context::new(false);
        context.meta_scope = region.class.scopes()?;
        context.clear_scopes = Some(ClearAmount::All);
        context.patterns = self.patterns(region.inside, Some(around))?;
        let pop = MatchOperation::Pop;
        let closing = self.matching(region.close, Class::Plain, &[], pop)?;
        context.patterns.push(closing);
        let opening = self.opening(around);
        self.contexts.insert(name, context);
        opening
    }

    fn opening(&self, Around { region, context }: Around<'_>) -> Built<Pattern> {
        let push = MatchOperation::Push(vec![reference(context)?]);
        self.matching(region.open, Class::Plain, region.heads, push)
    }

    fn matching(
        &self,
        pattern: &str,
        class: Class,
        groups: &[Class],
        operation: MatchOperation,
    ) -> Built<Pattern> {
        let groups = iter::zip(1.., groups);
        let groups = groups.map(|(group, class)| Ok((group, class.scopes()?)));
        let groups: Vec<_> = groups.collect::<Built<_>>()?;
        Ok(Pattern::Match(MatchPattern::new(
            false,
            format!("{}{pattern}", self.flags),
            class.scopes()?,
            Some(groups),
            operation,
            None,
        )))
    }
}

/// `syntect` lets no other crate write this enum down, but it does read one.
fn reference(context: &str) -> Result<ContextReference, ReferenceError> {
    let variant = MapDeserializer::new(iter::once(("Named", context)));
    ContextReference::deserialize(MapAccessDeserializer::new(variant))
}
