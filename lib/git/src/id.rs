use derive_more::{Display, From, Into};
use gix::ObjectId;

/// Where the program writes an id next to other text, it writes this many digits.
const ABBREVIATED_DIGITS: usize = 7;

/// The first digits of an id, for a reader. Two objects can share one.
#[derive(Clone, Debug, Display, Eq, Hash, PartialEq)]
pub struct AbbreviatedId(String);

macro_rules! object_id {
    ($(#[$meta:meta])* $name:ident) => {
        $(#[$meta])*
        #[derive(Clone, Copy, Debug, Display, Eq, From, Hash, Into, Ord, PartialEq, PartialOrd)]
        pub struct $name(ObjectId);

        impl $name {
            #[must_use]
            pub fn object_id(self) -> ObjectId {
                self.0
            }

            #[must_use]
            pub fn abbreviated(self) -> AbbreviatedId {
                AbbreviatedId(self.0.to_hex_with_len(ABBREVIATED_DIGITS).to_string())
            }
        }
    };
}

object_id!(
    /// Names a commit.
    CommitId
);
object_id!(
    /// Names a tree.
    TreeId
);
object_id!(
    /// Names the content of a file.
    BlobId
);
object_id!(
    /// Names an annotated tag's own object rather than what it points at.
    TagObjectId
);
