fn main() -> anyhow::Result<()> {
    spacesuit_wp001_schema_codegen::run(std::env::args_os().skip(1))
}
