/// Give the type of a test some capabilities of [`Host`](crate::Host), so that the test has
/// to write only the one that is different.
///
/// ```
/// use gitgrs_host::{FsRemoveFile, FsRename, delegate_to_host};
/// use std::{io, path::Path};
///
/// struct RenamesNothing;
/// delegate_to_host!(RenamesNothing: FsRemoveFile);
/// impl FsRename for RenamesNothing {
///     fn rename(_: &Path, _: &Path) -> io::Result<()> {
///         Err(io::ErrorKind::StorageFull.into())
///     }
/// }
/// ```
#[macro_export]
macro_rules! delegate_to_host {
    ($type:ident: $($capability:ident),+ $(,)?) => {
        $($crate::delegate_to_host!(@$capability $type);)+
    };
    (@FsCanonicalize $type:ident) => {
        $crate::delegate_to_host!(
            @method $type FsCanonicalize canonicalize(path: &std::path::Path)
                -> std::path::PathBuf
        );
    };
    (@FsCopy $type:ident) => {
        $crate::delegate_to_host!(
            @method $type FsCopy copy(from: &std::path::Path, to: &std::path::Path) -> u64
        );
    };
    (@FsCreateDir $type:ident) => {
        $crate::delegate_to_host!(
            @method $type FsCreateDir create_dir(path: &std::path::Path) -> ()
        );
    };
    (@FsLock $type:ident) => {
        $crate::delegate_to_host!(
            @method $type FsLock lock(file: &std::fs::File) -> ()
        );
    };
    (@FsOpen $type:ident) => {
        $crate::delegate_to_host!(
            @method $type FsOpen
            open(options: &std::fs::OpenOptions, path: &std::path::Path) -> std::fs::File
        );
    };
    (@FsReadToString $type:ident) => {
        $crate::delegate_to_host!(
            @method $type FsReadToString read_to_string(path: &std::path::Path) -> String
        );
    };
    (@FsRemoveDir $type:ident) => {
        $crate::delegate_to_host!(
            @method $type FsRemoveDir remove_dir(path: &std::path::Path) -> ()
        );
    };
    (@FsRemoveFile $type:ident) => {
        $crate::delegate_to_host!(
            @method $type FsRemoveFile remove_file(path: &std::path::Path) -> ()
        );
    };
    (@FsRename $type:ident) => {
        $crate::delegate_to_host!(
            @method $type FsRename rename(from: &std::path::Path, to: &std::path::Path) -> ()
        );
    };
    (@FsSymlink $type:ident) => {
        $crate::delegate_to_host!(
            @method $type FsSymlink
            symlink(original: &std::path::Path, link: &std::path::Path) -> ()
        );
    };
    (@FsSyncAll $type:ident) => {
        $crate::delegate_to_host!(
            @method $type FsSyncAll sync_all(file: &std::fs::File) -> ()
        );
    };
    (@IoCopy $type:ident) => {
        $crate::delegate_to_host!(
            @method $type IoCopy
            copy(from: &mut dyn std::io::Read, to: &mut dyn std::io::Write) -> u64
        );
    };
    (
        @method $type:ident $capability:ident
        $method:ident($($name:ident: $argument:ty),*) -> $result:ty
    ) => {
        impl $crate::$capability for $type {
            fn $method($($name: $argument),*) -> std::io::Result<$result> {
                <$crate::Host as $crate::$capability>::$method($($name),*)
            }
        }
    };
}
