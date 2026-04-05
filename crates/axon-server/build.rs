fn main() -> Result<(), Box<dyn std::error::Error>> {
    let proto_root = "../../proto";
    tonic_build::configure()
        .build_server(true)
        .build_client(true)
        .out_dir("src/gen")
        .compile(
            &[
                &format!("{proto_root}/axon/v1/projects.proto"),
                &format!("{proto_root}/axon/v1/tasks.proto"),
                &format!("{proto_root}/axon/v1/context.proto"),
            ],
            &[proto_root],
        )?;
    Ok(())
}
