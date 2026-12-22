/// Why a Lychee scene could not be read.
#[derive(Debug, thiserror::Error)]
pub enum LycheeError {
    #[error("cannot read the Lychee scene")]
    Io(#[from] std::io::Error),
    #[error("this is not a Lychee scene")]
    NotAScene,
    #[error("the Lychee scene's index is damaged")]
    BadIndex(#[from] serde_json::Error),
    #[error("the Lychee scene holds no {name}")]
    Missing { name: String },
    #[error("the Lychee scene is cut short: its index lists more than the file holds")]
    CutShort,
    #[error("{name} reaches past the end of the Lychee scene")]
    Truncated { name: String },
    #[error("the plate in the Lychee scene is damaged")]
    BadScene(#[from] rmp_serde::decode::Error),
    #[error("the mesh {name} in the Lychee scene is damaged")]
    BadMesh { name: String },
    #[error("{model} is a protected model of the Lychee library, which only Lychee may open")]
    Protected { model: String },
}
