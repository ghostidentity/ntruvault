use std::error::Error;

fn main() -> Result<(), Box<dyn Error>> {
    println!("cargo:rerun-if-changed=proto");
    let mut config = prost_build::Config::new();
    for secret in ["SecretKeys", "Vault", "Entry"] {
        // Erase these from memory after use.
        config.type_attribute(
            format!("ntruplus.{secret}"),
            "#[derive(zeroize::Zeroize, zeroize::ZeroizeOnDrop)]",
        );
    }
    config.compile_fds(protox::compile(["proto/ntruplus.proto"], ["proto"])?)?;

    slint_build::compile_with_config(
        "ui/app.slint",
        slint_build::CompilerConfiguration::new()
            .with_style("fluent".into())
            // Lets the test find the elements of the window.
            .with_debug_info(std::env::var("PROFILE")? == "debug"),
    )?;
    Ok(())
}
