fn main() -> Result<(), Box<dyn std::error::Error>> {
    tonic_prost_build::configure().compile_protos(
        &[
            "proto/catalog_types.proto",
            "proto/tracks.proto",
            "proto/categories.proto",
            "proto/likes.proto",
            "proto/audio_processing.proto",
            "proto/playlists.proto",
        ],
        &["proto"],
    )?;
    Ok(())
}
