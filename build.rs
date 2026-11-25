fn main() -> Result<(), Box<dyn std::error::Error>> {
    tonic_prost_build::compile_protos("proto/music.proto")?;
    tonic_prost_build::compile_protos("proto/categories.proto")?;
    tonic_prost_build::compile_protos("proto/likes.proto")?;
    tonic_prost_build::compile_protos("proto/audio_processing.proto")?;
    tonic_prost_build::compile_protos("proto/playlists.proto")?;
    Ok(())
}
