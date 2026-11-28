use umbriel::{LinkMany, LinkOne, Model, RecordId, SchemaGetter, model};

#[model(node, table = "weapon")]
pub struct Weapon {
    pub id: RecordId<Self>,
}

#[model(node, table = "ship")]
pub struct Ship {
    pub id: RecordId<Self>,
}

#[model(node, table = "pilot")]
pub struct Pilot {
    pub id: RecordId<Self>,
    #[orm(link_one = "Weapon")]
    pub weapon: LinkOne<Weapon>,
    #[orm(link_many = "Ship")]
    pub ships: LinkMany<Ship>,
}

// T22: a link field's membership operators take ids of the linked model only.
fn main() {
    let schema = Pilot::schema();
    let _ = schema.weapon.inside([Ship::id("one")]);
    let _ = schema.ships.contains(Weapon::id("laser"));
}
