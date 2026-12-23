use super::*;
use crate::fixtures::{profile, trees_on};
use crate::{Profiles, SupportPoint};
use core_geometry::{Mesh, Transform};

/// Two tips close enough to share a trunk and a third further off to the side that joins
/// them lower down, all 20 mm over the plate.
fn branched() -> SupportTree {
    let points: Vec<SupportPoint> = [(10.0, 10.0), (13.0, 10.0), (11.5, 16.0)]
        .into_iter()
        .map(|(x, y)| SupportPoint::new(Vec3::new(x, y, 20.0)))
        .collect();
    let mut trees = trees_on(
        &points,
        &Mesh::default(),
        Transform::default(),
        Profiles::single(&profile()),
    );
    assert_eq!(trees.len(), 1, "the three tips share a trunk");
    trees.remove(0)
}

/// The node a tip hangs its head on: the one under the leaf holding `point`.
fn neck_under(tree: &SupportTree, point: usize) -> usize {
    tree.nodes()
        .iter()
        .find(|node| node.point == Some(point))
        .and_then(|node| node.parent)
        .expect("a tip of a branched tree hangs from a neck")
}

/// A joint at `z` hanging from `parent`.
fn joint(z: Scalar, parent: Option<usize>) -> TreeNode {
    TreeNode {
        position: Vec3::Z * z,
        radius_mm: 0.5,
        parent,
        point: None,
        head: None,
    }
}

#[test]
fn a_tree_stands_from_joints_that_all_come_down_to_its_root() {
    let landing = Landing::on_part(Vec3::ZERO);
    let nodes = vec![joint(9.0, Some(1)), joint(5.0, None), joint(8.0, Some(1))];
    let tree = SupportTree::standing(nodes.clone(), 1, landing, 3).expect("they all do");
    assert_eq!((tree.nodes(), tree.group()), (&nodes[..], 3));
    assert_eq!(tree.root().position, Vec3::Z * 5.0);
}

#[test]
fn joints_that_do_not_come_down_to_the_root_are_no_tree() {
    let landing = Landing::on_part(Vec3::ZERO);
    let root = joint(1.0, None);
    for (why, nodes, at) in [
        ("no joints at all", vec![], 0),
        (
            "a root hanging from another",
            vec![joint(1.0, Some(1)), root],
            0,
        ),
        ("two roots", vec![root, root], 0),
        (
            "a parent that is not there",
            vec![root, joint(2.0, Some(7))],
            0,
        ),
        (
            "two joints hanging from each other",
            vec![root, joint(2.0, Some(2)), joint(3.0, Some(1))],
            0,
        ),
    ] {
        assert!(
            SupportTree::standing(nodes, at, landing, 0).is_none(),
            "{why}"
        );
    }
}

#[test]
fn a_tree_renumbered_builds_its_trunk_and_heads_to_the_groups_they_became() {
    let mut tree = branched();
    let leaf = (tree.nodes().iter()).position(|node| node.point == Some(2));
    let leaf = leaf.expect("tip 2 is a leaf");
    tree.nodes[leaf].head = Some(1);

    tree.renumber_groups(|group| group + 3);

    assert_eq!(tree.group(), 3, "the trunk of group 0 is now group 3's");
    assert_eq!(
        tree.head_group(leaf),
        4,
        "the head of group 1 is now group 4's"
    );
}

#[test]
fn cutting_a_strut_takes_what_it_holds_and_leaves_the_rest_standing() {
    let tree = branched();
    let left = tree
        .without(&[neck_under(&tree, 2)])
        .expect("two tips are still held");

    assert_eq!(left.tip_count(), 2);
    assert_eq!(left.points().collect::<Vec<_>>(), vec![0, 1]);
    assert_eq!(
        left.landing(),
        tree.landing(),
        "the trunk stands where it stood"
    );
    for (child, parent) in left.struts() {
        assert!(
            child < left.nodes().len() && parent < left.nodes().len(),
            "every strut still runs between two nodes of the tree"
        );
    }
    assert!(
        left.nodes()
            .iter()
            .enumerate()
            .all(|(at, node)| node.is_leaf() || left.struts().any(|(_, parent)| parent == at)),
        "no joint is left holding nothing"
    );
}

#[test]
fn cutting_the_joint_two_tips_meet_at_takes_both() {
    let tree = branched();
    let joint = tree.nodes()[neck_under(&tree, 0)]
        .parent
        .expect("the neck hangs from the joint the pair meets at");
    let left = tree.without(&[joint]).expect("the third tip is still held");
    assert_eq!(left.points().collect::<Vec<_>>(), vec![2]);
}

/// A tip of group 0 and a tip of group 1, which has the heavier head and the same
/// width, grown into one trunk built to group 1.
fn mixed() -> SupportTree {
    let mut heavy = profile();
    heavy.tip.contact_diameter_mm += 0.2;
    let table = [profile(), heavy];
    let points = [
        SupportPoint::new(Vec3::new(10.0, 10.0, 20.0)),
        SupportPoint::new(Vec3::new(13.0, 10.0, 20.0)).in_group(1),
    ];
    let profiles = Profiles::new(&table).expect("two groups");
    let mut trees = trees_on(&points, &Mesh::default(), Transform::default(), profiles);
    assert_eq!(trees.len(), 1, "the two tips share a trunk");
    trees.remove(0)
}

#[test]
fn dropping_the_group_of_a_merged_tip_takes_that_tip_alone() {
    let tree = mixed();
    let mut left = tree.without_group(0).expect("the heavy tip still stands");
    assert_eq!(left.tip_groups().collect::<Vec<_>>(), vec![1]);
    assert!(left.close_up_over(0), "group 1 moves down into the gap");
    assert_eq!(left.group(), 0);
    assert_eq!(left.tip_groups().collect::<Vec<_>>(), vec![0]);
    assert!(
        tree.without_group(1).is_none(),
        "the trunk goes with the group it is built to"
    );
}

#[test]
fn a_tree_moved_to_a_group_takes_every_head_with_it() {
    let mut tree = mixed();
    tree.set_group(3);
    assert_eq!(tree.tip_groups().collect::<Vec<_>>(), vec![3, 3]);
}

#[test]
fn cutting_every_tip_leaves_no_support() {
    let tree = branched();
    let necks: Vec<usize> = (0..3).map(|point| neck_under(&tree, point)).collect();
    assert!(tree.without(&necks).is_none());
}

#[test]
fn cutting_the_root_leaves_no_support() {
    let tree = branched();
    assert!(tree.without(&[tree.root_index()]).is_none());
}
