/// Give the type of a test some capabilities of [`Host`](crate::Host), so that the test has
/// to write only the one that is different.
///
/// ```
/// use gitgrs_host::{FsCreateDirAll, FsRename, delegate_to_host};
/// use std::{io, path::Path};
///
/// struct RenamesNothing;
/// delegate_to_host!(RenamesNothing: FsCreateDirAll);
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
    (@FsCreateDirAll $type:ident) => {
        $crate::delegate_to_host!(
            @method $type FsCreateDirAll create_dir_all(path: &std::path::Path) -> ()
        );
    };
    (@FsReadToString $type:ident) => {
        $crate::delegate_to_host!(
            @method $type FsReadToString read_to_string(path: &std::path::Path) -> String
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
    (@FsCreate $type:ident) => {
        impl $crate::FsCreate for $type {
            type File = <$crate::Host as $crate::FsCreate>::File;

            fn create(path: &std::path::Path) -> std::io::Result<Self::File> {
                <$crate::Host as $crate::FsCreate>::create(path)
            }
        }
    };
    (@FsLock $type:ident) => {
        impl $crate::FsLock for $type {
            fn lock(file: &Self::File) -> std::io::Result<()> {
                <$crate::Host as $crate::FsLock>::lock(file)
            }
        }
    };
    (@FsSyncAll $type:ident) => {
        impl $crate::FsSyncAll for $type {
            fn sync_all(file: &Self::File) -> std::io::Result<()> {
                <$crate::Host as $crate::FsSyncAll>::sync_all(file)
            }
        }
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
