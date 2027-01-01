/// Give a type every capability of the file system that this crate uses, and let
/// [`Faults`] decide what fails.
#[macro_export]
macro_rules! fail_as_planned {
    ($disk:ident, $faults:ident) => {
        $crate::fail_as_planned!(
            @methods $disk $faults
            FsCreateDir::create_dir(path: &std::path::Path) -> ();
            FsOpen::open(
                options: &std::fs::OpenOptions, path: &std::path::Path
            ) -> std::fs::File;
            FsRemoveDir::remove_dir(path: &std::path::Path) -> ();
            FsRemoveFile::remove_file(path: &std::path::Path) -> ();
            FsRename::rename(from: &std::path::Path, to: &std::path::Path) -> ();
            FsSymlink::symlink(original: &std::path::Path, link: &std::path::Path) -> ();
        );
        impl gitgrs_host::IoCopy for $disk {
            fn copy(
                from: &mut dyn std::io::Read,
                to: &mut dyn std::io::Write,
            ) -> std::io::Result<u64> {
                if let Err(error) = $faults.attempt() {
                    // A disk that fills up takes some bytes first.
                    std::io::copy(&mut std::io::Read::take(from, 1), to)?;
                    return Err(error);
                }
                <gitgrs_host::Host as gitgrs_host::IoCopy>::copy(from, to)
            }
        }
    };
    (@methods $disk:ident $faults:ident $(
        $capability:ident::$method:ident($($name:ident: $argument:ty),*) -> $result:ty;
    )*) => {$(
        impl gitgrs_host::$capability for $disk {
            fn $method($($name: $argument),*) -> std::io::Result<$result> {
                $faults.attempt()?;
                <gitgrs_host::Host as gitgrs_host::$capability>::$method($($name),*)
            }
        }
    )*};
}
