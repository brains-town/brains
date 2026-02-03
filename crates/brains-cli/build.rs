use std::path::PathBuf;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let protoc_path = protoc_bin_vendored::protoc_bin_path()
        .map_err(|error| format!("failed to locate vendored protoc: {error}"))?;
    let include_path = protoc_bin_vendored::include_path()
        .map_err(|error| format!("failed to locate vendored protoc includes: {error}"))?;

    let manifest_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let repo_root = manifest_dir
        .ancestors()
        .nth(2)
        .ok_or("unable to resolve repo root for proto paths")?;

    let proto_root = match std::env::var("BRAINS_PROTOCOL_DIR") {
        Ok(dir) => resolve_proto_root(PathBuf::from(dir))?,
        Err(_) => repo_root.join("proto/brains-protocol/proto"),
    };

    let types_proto = proto_root.join("brains/v1/types.proto");
    let service_proto = proto_root.join("brains/v1/service.proto");
    if !types_proto.exists() || !service_proto.exists() {
        return Err(format!(
            "proto files not found. Expected {} and {}. Set BRAINS_PROTOCOL_DIR or init submodule at proto/brains-protocol",
            types_proto.display(),
            service_proto.display()
        )
        .into());
    }

    println!("cargo:rerun-if-changed={}", types_proto.display());
    println!("cargo:rerun-if-changed={}", service_proto.display());

    let mut config = prost_build::Config::new();
    config.protoc_executable(protoc_path);
    config.protoc_arg("-I");
    config.protoc_arg(include_path);

    tonic_prost_build::configure()
        .build_server(false)
        .build_client(true)
        .compile_with_config(
            config,
            &[types_proto, service_proto],
            &[proto_root],
        )?;

    Ok(())
}

fn resolve_proto_root(protocol_dir: PathBuf) -> Result<PathBuf, Box<dyn std::error::Error>> {
    let direct = protocol_dir.join("brains/v1/types.proto");
    if direct.exists() {
        return Ok(protocol_dir);
    }

    let nested = protocol_dir.join("proto/brains/v1/types.proto");
    if nested.exists() {
        return Ok(protocol_dir.join("proto"));
    }

    Err(format!(
        "BRAINS_PROTOCOL_DIR must point to brains-protocol root or proto dir, got {}",
        protocol_dir.display()
    )
    .into())
}
