fn main() {
    // 注意：app.manifest 作为全局权威 PerMonitorV2 清单源保存在本 crate 根目录；
    // 因 GNU ld 对 .rlib 归档无符号引用的 .rsrc 对象默认不提取，最终可执行文件通过各自 bin build.rs
    // (如 apps/prism-mvp/build.rs) 使用 rustc-link-arg-bins 直接链接 COFF 资源对象以确保 100% 嵌入 .rsrc。
    println!("cargo:rerun-if-changed=app.manifest");
}
