//! Languages for proofs.

use super::parts::{DOUBLED_QUOTE, LONG_QUOTES, NUMBER, TEXT};
use crate::language::{Class, Language, Rule};

/// The comments of ML, which nest.
const ML_COMMENT: Rule = Rule::region(Class::Comment, [r"\(\*", r"\*\)"], &[Rule::Itself]);

pub(super) const ROCQ: Language = Language {
    name: "Rocq",
    files: "rocq coq",
    ignores_case: false,
    rules: &[
        ML_COMMENT,
        Rule::region(Class::Text, LONG_QUOTES, &[DOUBLED_QUOTE]),
        Rule::Groups(
            &[Class::Keyword, Class::Function],
            r"\b(Theorem|Lemma|Corollary|Proposition|Fact|Remark|Example|Definition|Fixpoint|CoFixpoint|Inductive|CoInductive|Record|Structure|Class|Instance|Ltac|Let|Parameter|Axiom|Hypothesis|Variable|Module|Section|End)\s+([A-Za-z_][\w']*)",
        ),
        Rule::Words(
            Class::Keyword,
            "Abort About Admitted Arguments Axiom Axioms Canonical Check Class Close \
             CoFixpoint CoInductive Coercion Compute Context Corollary Create Declare Defined \
             Definition Delimit End Eval Example Existing Export Extraction Fact Fixpoint From \
             Function Global Goal Hint Hypotheses Hypothesis Implicit Import Include Inductive \
             Infix Instance Lemma Let Local Ltac Ltac2 Module Notation Opaque Open Parameter \
             Parameters Polymorphic Print Program Proof Proposition Qed Record Remark Require \
             Reserved Resolve Rewrite Save Scope Search Section Set Show Strategy Structure \
             Theorem Transparent Type Types Universe Unset Variable Variables",
        ),
        Rule::Words(
            Class::Keyword,
            "as at cofix else end exists2 exists fix for forall fun if in let match return \
             struct then using where with",
        ),
        Rule::Words(
            Class::Function,
            "apply assert assumption auto autorewrite case cbn cbv change clear congruence \
             constructor contradiction cut destruct discriminate do eapply eauto econstructor \
             elim exact f_equal field firstorder fold generalize idtac induction injection \
             intro intros intuition inversion lazymatch left lia lra now omega pattern pose \
             progress reflexivity remember rename repeat replace revert rewrite right ring \
             simpl solve specialize split subst symmetry tauto transitivity trivial try unfold \
             unshelve",
        ),
        Rule::Words(Class::Type, "Prop Set SProp nat bool list option unit"),
        Rule::Words(
            Class::Constant,
            "true false True False None Some O S nil cons tt",
        ),
        NUMBER,
    ],
};

pub(super) const TLA: Language = Language {
    name: "TLA+",
    files: "tla",
    ignores_case: false,
    rules: &[
        Rule::Match(Class::Comment, r"\\\*.*"),
        ML_COMMENT,
        TEXT,
        Rule::Groups(
            &[Class::Keyword, Class::Type],
            r"\b(MODULE|INSTANCE|EXTENDS)\s+(\w+)",
        ),
        Rule::Groups(
            &[Class::Function],
            r"^\s*(?:LET\s+)?([A-Za-z_]\w*)(?:\([^)\n]*\))?\s*==(?:[^=]|$)",
        ),
        Rule::Words(
            Class::Keyword,
            "MODULE EXTENDS INSTANCE LOCAL CONSTANT CONSTANTS VARIABLE VARIABLES RECURSIVE \
             ASSUME ASSUMPTION AXIOM THEOREM LEMMA COROLLARY PROPOSITION LET IN IF THEN ELSE \
             CASE OTHER CHOOSE ENABLED UNCHANGED SUBSET UNION DOMAIN EXCEPT WITH LAMBDA PROOF \
             PROVE BY DEF DEFS OBVIOUS OMITTED QED SUFFICES HAVE TAKE PICK WITNESS NEW USE HIDE",
        ),
        Rule::Words(Class::Constant, "TRUE FALSE BOOLEAN STRING"),
        Rule::Match(Class::Keyword, r"\\[A-Za-z]+"),
        Rule::Match(Class::Keyword, r"/\\|\\/|\[\]|<>|~>|=>|\|->"),
        NUMBER,
    ],
};
