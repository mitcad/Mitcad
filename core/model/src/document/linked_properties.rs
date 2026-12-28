// SPDX-License-Identifier: MIT
//! Property Sets through linked designs (mitcad#4504): a component
//! inserted as Linked takes the stored properties of its component in the
//! linked design (a whole design: its root's; one linked as its one
//! component: that component's), of source `linked`, and follows them when
//! the design's file is read again after it changed (Update Link, Update
//! All Links, opening): a value the user changed on the linked component
//! stays, the design's kept as its source value (shown edited), and one
//! the design no longer gives goes unless the user changed it. A value that
//! refers to the design's parameters or other properties comes in filled
//! in, as the design shows it; one that refers to a value worked out
//! (`{Mass}`) stays as written, so that the linked component fills it in
//! from its own bodies. Chosen parts of a design and linked boards (whose
//! properties come from their files, `board_link.rs`) take none of these.

use super::DocState;
use super::property_references::{NumberReference, refers};
use crate::ids::ComponentUid;
use crate::properties::{
    BaseType, Property, PropertyGroup, PropertyOwner, PropertyValue, Source, same_name,
};

/// The properties each linked component takes from its design's file read
/// again, by component.
pub(super) type LinkedProperties = Vec<(ComponentUid, Vec<PropertyGroup>)>;

/// The properties a component linked from the design `source` takes from
/// its `component` there: every stored set but the print settings' (they
/// name the design's own profiles), each property of source `linked`, an
/// own type's value under its base type (a number keeping its type's unit
/// label), a value that refers to the design's parameters or stored
/// properties filled in.
pub(super) fn design_properties(source: &DocState, component: ComponentUid) -> Vec<PropertyGroup> {
    let owner = PropertyOwner::Component(component);
    source
        .properties
        .sets(owner)
        .iter()
        .filter(|group| crate::print_profile::print_set_of(&group.name).is_none())
        .filter_map(|group| {
            let properties: Vec<Property> = group
                .properties
                .iter()
                .filter_map(|p| linked_property(source, owner, p))
                .collect();
            (!properties.is_empty()).then(|| PropertyGroup {
                name: group.name.clone(),
                properties,
            })
        })
        .collect()
}

/// One of `owner`'s stored properties in the design `source` as the
/// component linking it stores it; none for one of a type the design does
/// not define.
fn linked_property(source: &DocState, owner: PropertyOwner, p: &Property) -> Option<Property> {
    let mut property = p.clone();
    // A number's parameter reference (mitcad#5434) comes in as the
    // design's parameter's value; one that is not filled in as written.
    let reference = source.number_reference(p);
    if let Some(NumberReference::Value(value)) = reference {
        property.value = PropertyValue::Number(value);
    }
    if BaseType::parse(&property.ty).is_none() {
        let own = source.properties.own_type(&property.ty)?;
        if own.base == BaseType::Number && property.unit.is_none() {
            property.unit = own.unit.clone();
        }
        property.ty = own.base.as_str().to_owned();
    }
    if let PropertyValue::Text(text) = &property.value
        && reference.is_none()
        && refers(&property.value)
    {
        property.value = PropertyValue::Text(source.fill_stored_references(owner, p, text).text);
    }
    property.source = Source::Linked;
    property.imported = None;
    Some(property)
}

impl DocState {
    /// A component takes the properties its source gives it (`read`,
    /// each of source `kind`: a linked board's file, `pcb`, or a linked
    /// design, `linked`): a value the user changed stays (it keeps the
    /// source's as its source value), and one the source no longer gives
    /// goes unless the user changed it. Properties of other sources are
    /// left alone; a value the user gave a linked design's component
    /// before its design gave one stays too, the design's as its source
    /// value (the same value: the design's).
    pub(super) fn follow_source_properties(
        &mut self,
        component: ComponentUid,
        read: &[PropertyGroup],
        kind: Source,
    ) {
        let owner = PropertyOwner::Component(component);
        let given = |set: &str, key: &str| {
            read.iter().any(|g| {
                same_name(&g.name, set) && g.properties.iter().any(|p| same_name(&p.key, key))
            })
        };
        let gone: Vec<(String, String)> = self
            .properties
            .sets(owner)
            .iter()
            .flat_map(|g| {
                g.properties
                    .iter()
                    .filter(|p| p.source == kind && !p.edited())
                    .map(|p| (g.name.clone(), p.key.clone()))
            })
            .filter(|(set, key)| !given(set, key))
            .collect();
        for (set, key) in gone {
            self.properties.remove(owner, &set, &key);
        }
        for group in read {
            for property in &group.properties {
                match self.properties.get(owner, &group.name, &property.key) {
                    Some(old) if old.edited() => {
                        let mut kept = old.clone();
                        kept.imported = Some(property.value.clone());
                        self.properties.put(owner, &group.name, kept);
                    }
                    Some(old)
                        if kind == Source::Linked
                            && old.source != kind
                            && !old.value.same(&property.value) =>
                    {
                        let mut kept = old.clone();
                        kept.source = kind;
                        kept.imported = Some(property.value.clone());
                        self.properties.put(owner, &group.name, kept);
                    }
                    _ => self.properties.put(owner, &group.name, property.clone()),
                }
            }
        }
    }

    /// The linked components take the properties their designs gave them
    /// when read again (`file_link_updates`); one no longer linked, or no
    /// longer there, takes none.
    pub(super) fn take_linked_properties(&mut self, linked: LinkedProperties) {
        for (component, groups) in linked {
            let still = self
                .assembly
                .component(component)
                .is_some_and(|c| c.link.as_ref().is_some_and(|l| l.board.is_none()));
            if still {
                self.follow_source_properties(component, &groups, Source::Linked);
            }
        }
    }

    /// The components whose properties taking `linked` changes
    /// ([`DocState::take_linked_properties`]).
    pub(super) fn properties_changing(
        &self,
        linked: &[(ComponentUid, Vec<PropertyGroup>)],
    ) -> Vec<ComponentUid> {
        if linked.is_empty() {
            return Vec::new();
        }
        let mut next = self.clone();
        next.take_linked_properties(linked.to_vec());
        linked
            .iter()
            .map(|(c, _)| *c)
            .filter(|c| {
                let owner = PropertyOwner::Component(*c);
                next.properties.sets(owner) != self.properties.sets(owner)
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(key: &str, value: &str, source: Source) -> Property {
        Property::new(
            key,
            BaseType::Text,
            PropertyValue::Text(value.to_owned()),
            source,
        )
    }

    fn group(properties: Vec<Property>) -> Vec<PropertyGroup> {
        vec![PropertyGroup {
            name: "Identity".to_owned(),
            properties,
        }]
    }

    #[test]
    fn a_users_value_stays_and_the_designs_is_its_source_value() {
        let mut state = DocState::default();
        let c = state.assembly.create(Some("Part"), None);
        let owner = PropertyOwner::Component(c);
        let first = group(vec![
            text("Part number", "P-1", Source::Linked),
            text("Description", "Bracket", Source::Linked),
            text("Finish", "Raw", Source::Linked),
        ]);
        state.follow_source_properties(c, &first, Source::Linked);
        assert_eq!(state.properties.sets(owner)[0].properties.len(), 3);
        // The user changes the Description on the linked component.
        let mut changed = state
            .properties
            .get(owner, "Identity", "Description")
            .unwrap()
            .clone();
        changed.imported = Some(changed.value.clone());
        changed.value = PropertyValue::Text("Bracket, left".to_owned());
        state.properties.put(owner, "Identity", changed);
        // The design changes its number and description and drops Finish.
        let second = group(vec![
            text("Part number", "P-2", Source::Linked),
            text("Description", "Angle bracket", Source::Linked),
        ]);
        state.follow_source_properties(c, &second, Source::Linked);
        let get = |key: &str| state.properties.get(owner, "Identity", key).cloned();
        assert_eq!(
            get("Part number").unwrap().value,
            PropertyValue::Text("P-2".to_owned())
        );
        let description = get("Description").unwrap();
        assert_eq!(
            description.value,
            PropertyValue::Text("Bracket, left".to_owned())
        );
        assert_eq!(
            description.imported,
            Some(PropertyValue::Text("Angle bracket".to_owned()))
        );
        assert!(get("Finish").is_none());
    }

    #[test]
    fn a_value_typed_before_the_design_gave_one_stays() {
        let mut state = DocState::default();
        let c = state.assembly.create(Some("Part"), None);
        let owner = PropertyOwner::Component(c);
        state
            .properties
            .put(owner, "Identity", text("Part number", "MINE", Source::User));
        state
            .properties
            .put(owner, "Identity", text("Mark", "M", Source::User));
        state.follow_source_properties(
            c,
            &group(vec![
                text("Part number", "P-1", Source::Linked),
                text("Mark", "M", Source::Linked),
            ]),
            Source::Linked,
        );
        let number = state
            .properties
            .get(owner, "Identity", "Part number")
            .unwrap();
        assert_eq!(number.value, PropertyValue::Text("MINE".to_owned()));
        assert_eq!(number.source, Source::Linked);
        assert!(number.edited());
        // The same value: the design's.
        let mark = state.properties.get(owner, "Identity", "Mark").unwrap();
        assert_eq!(mark.source, Source::Linked);
        assert!(!mark.edited());
    }

    #[test]
    fn only_components_whose_properties_differ_are_changing() {
        let mut state = DocState::default();
        let c = state.assembly.create(Some("Part"), None);
        // Nothing read, a design that gives none, and a component that is
        // not linked (it takes none).
        assert!(state.properties_changing(&[]).is_empty());
        assert!(state.properties_changing(&[(c, Vec::new())]).is_empty());
        let given = group(vec![text("Part number", "P-1", Source::Linked)]);
        assert!(state.properties_changing(&[(c, given.clone())]).is_empty());
        // Linked: until it has taken them.
        let link = serde_json::json!({"path": "part.mitcad", "digest": "", "feature": "F1"});
        let link: crate::assembly::ExternalLink = serde_json::from_value(link).unwrap();
        state.assembly.component_mut(c).unwrap().link = Some(link);
        assert_eq!(state.properties_changing(&[(c, given.clone())]), [c]);
        state.take_linked_properties(vec![(c, given.clone())]);
        assert!(state.properties_changing(&[(c, given)]).is_empty());
    }
}
