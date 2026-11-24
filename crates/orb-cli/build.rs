fn main() {
    #[cfg(windows)]
    {
        embed_resource::compile("src/app_icon.rc", Vec::<String>::new());
    }
}
