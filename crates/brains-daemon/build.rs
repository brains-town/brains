fn main() -> Result<(), Box<dyn std::error::Error>> {
    let protoc_path = protoc_bin_vendored::protoc_bin_path()
        .map_err(|error| format!("failed to locate vendored protoc: {error}"))?;
    std::env::set_var("PROTOC", protoc_path);

    let include_path = protoc_bin_vendored::include_path()
        .map_err(|error| format!("failed to locate vendored protoc includes: {error}"))?;
    std::env::set_var("PROTOC_INCLUDE", include_path);

    tonic_prost_build::configure()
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
