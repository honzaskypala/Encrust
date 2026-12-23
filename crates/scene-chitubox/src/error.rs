/// Why a Chitubox project could not be read.
#[derive(Debug, thiserror::Error)]
pub enum ChituboxError {
    #[error("cannot read the Chitubox project")]
    Io(#[from] std::io::Error),
    #[error("this is not a Chitubox project")]
    NotAScene,
    #[error("{what} reaches past the end of the Chitubox project")]
    Truncated { what: String },
    #[error("the mesh of {model} in the Chitubox project is damaged")]
    BadMesh { model: String },
    #[error("the supports of {model} in the Chitubox project are damaged")]
    BadSupports { model: String },
}
