fn main() -> Result<(), Box<dyn std::error::Error>> {
    tonic_build::configure()
        .build_server(true)
        .build_client(true)
        .compile_protos(
            &[
                "../../brains-protocol/proto/brains/v1/types.proto",
                "../../brains-protocol/proto/brains/v1/service.proto",
            ],
            &["../../brains-protocol/proto/"],
        )?;

    Ok(())
}
