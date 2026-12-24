use core_geometry::{DEFAULT_WELD_TOLERANCE, Mesh, Scalar, diagnose, weld};

/// Heights nearer than this are one level, mm: the file rounds them.
const LEVEL_MM: Scalar = 0.01;

/// What a raft is made of.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RaftKind {
    /// A slab under all of a model's supports, which may have a lip.
    Slab,
    /// A slab with holes through it, square or six-sided.
    Grid,
    /// A pad under each support, and strips from one to the next.
    Strips,
}

/// What a model's supports stand on where they have no feet.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Raft {
    pub kind: RaftKind,
    /// How thick it is without its lip, mm.
    pub thickness_mm: Scalar,
}

impl Raft {
    /// The raft one of whose `bodies` is drawn as `mesh`, or `None` where that is flat.
    pub(crate) fn drawn(mesh: &Mesh, bodies: usize) -> Option<Self> {
        let levels = mesh.vertices.iter().map(|corner| corner.z);
        let bottom = levels.clone().reduce(Scalar::min)?;
        let top = (levels.filter(|level| *level > bottom + LEVEL_MM)).reduce(Scalar::min)?;
        let kind = if bodies > 1 {
            RaftKind::Strips
        } else if is_pierced(mesh) {
            RaftKind::Grid
        } else {
            RaftKind::Slab
        };
        Some(Self {
            kind,
            thickness_mm: top - bottom,
        })
    }
}

/// Every hole through a body takes two off its Euler characteristic; nothing else goes under zero.
fn is_pierced(mesh: &Mesh) -> bool {
    diagnose(&weld(mesh, DEFAULT_WELD_TOLERANCE).mesh).euler_characteristic < 0
}

#[cfg(test)]
mod tests;
