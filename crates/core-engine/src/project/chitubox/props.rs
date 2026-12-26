use core_geometry::Vec3;
use core_supports::{Landing, TreeNode};
use scene_chitubox::PartKind;

use super::frame::{Link, SAME_JOINT_MM};
use super::groups::{Sizes, hundredths};
use super::trees::{Builder, Tree};

/// The joints of a pillar from its foot up, each with the strut under it.
type Column = Vec<(usize, Option<usize>)>;

impl Builder<'_> {
    /// The pillars that hold no contact and are tied to one of `trees`: a lone tall trunk has
    /// nothing else to be braced to. The struts they are made of are `used` then.
    pub(super) fn props(&self, trees: &[Tree], used: &mut [bool]) -> Vec<Tree> {
        let links = self.frame.links();
        let carried: Vec<bool> = (links.iter())
            .map(|links| links.iter().any(|link| used[link.strut]))
            .collect();
        let mut idle = self.columns(&links);
        idle.retain(|column| !(column.iter()).any(|(_, strut)| strut.is_some_and(|at| used[at])));
        (idle.iter())
            .filter_map(|column| self.prop(column, &links, &carried, (trees, used)))
            .collect()
    }

    /// Every pillar that comes down to the plate, once.
    fn columns(&self, links: &[Vec<Link>]) -> Vec<Column> {
        let joints = &self.frame.joints;
        let mut grounds = self.feet.grounds(self.frame);
        grounds.retain(|ground| !joints[*ground].is_contact);
        grounds.sort_by(|a, b| joints[*a].at.z.total_cmp(&joints[*b].at.z));
        let mut taken = vec![false; joints.len()];
        let mut columns = Vec::new();
        for ground in grounds {
            if taken[ground] {
                continue;
            }
            let foot = joints[ground].at;
            let above = |(joint, _): &(usize, Option<usize>)| {
                let up = links[*joint].iter().find(|link| {
                    let to = joints[link.to].at;
                    self.frame.struts[link.strut].part.kind == PartKind::Pillar
                        && to.z > joints[*joint].at.z
                        && to.truncate().distance(foot.truncate()) <= SAME_JOINT_MM
                })?;
                Some((up.to, Some(up.strut)))
            };
            let column: Column = std::iter::successors(Some((ground, None)), above).collect();
            for (joint, _) in &column {
                taken[*joint] = true;
            }
            columns.push(column);
        }
        columns
    }

    /// `column` up to the highest strut that rises from it to a support that stands, with that
    /// strut.
    fn prop(
        &self,
        column: &Column,
        links: &[Vec<Link>],
        carried: &[bool],
        (trees, used): (&[Tree], &mut [bool]),
    ) -> Option<Tree> {
        let at = |joint: usize| self.frame.joints[joint].at;
        let radius_mm = |strut: usize| self.frame.struts[strut].radius_mm();
        let foot = at(column[0].0);
        let pillar = column.iter().find_map(|(_, strut)| *strut)?;
        let sizes = self.like(trees, pillar, foot)?;
        let least_z = self.feet.least_z(&sizes);
        let (top, tie) = (column.iter().enumerate().rev())
            .filter(|(_, (joint, _))| at(*joint).z > least_z)
            .find_map(|(top, (joint, _))| {
                let rises = |link: &&Link| carried[link.to] && at(link.to).z > at(*joint).z;
                Some((top, links[*joint].iter().find(rises)?))
            })?;
        for strut in column[..=top].iter().filter_map(|(_, strut)| *strut) {
            used[strut] = true;
        }
        used[tie.strut] = true;
        let node = |joint: usize, strut: usize, parent: Option<usize>| TreeNode {
            position: at(joint),
            radius_mm: radius_mm(strut),
            parent,
            point: None,
            head: None,
        };
        Some(Tree {
            nodes: vec![
                node(column[top].0, pillar, None),
                node(tie.to, tie.strut, Some(0)),
            ],
            tips: Vec::new(),
            landing: Landing {
                on_model: false,
                ..Landing::on_part(foot.with_z(self.feet.plate_z))
            },
            prop: Some(sizes),
        })
    }

    /// The sizes of a support of `trees` with such a `pillar` and foot, else of any.
    fn like(&self, trees: &[Tree], pillar: usize, foot: Vec3) -> Option<Sizes> {
        let pillar = hundredths(self.frame.struts[pillar].radius_mm() * 2.0);
        let foot = self.feet.under(foot);
        let mut all = (trees.iter().flat_map(|tree| &tree.tips)).map(|(_, tip)| tip.sizes);
        (all.clone())
            .find(|sizes| sizes.pillar == pillar && sizes.foot == foot)
            .or_else(|| all.next())
    }
}
