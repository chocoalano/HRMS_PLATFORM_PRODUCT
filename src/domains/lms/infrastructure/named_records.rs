//! The department and position names that assignment rules are written with.

use laravel::model::update;

use super::records::LmsAssignmentRule as RuleRow;
use crate::domains::organization::{Answering, Field, NamedRecords, same_name};
use crate::shared::tenancy::TenantScope;

pub struct RuleNames;

impl NamedRecords for RuleNames {
    fn rename<'a>(&'a self, scope: TenantScope, field: Field, from: &'a str, to: &'a str) -> Answering<'a, ()> {
        Box::pin(async move {
            let kind = match field {
                Field::Department => "department",
                Field::Position => "position",
            };
            let rules = RuleRow::query()
                .filter(RuleRow::tenant_id.eq(scope.id()) & RuleRow::kind.eq(kind.to_owned()))
                .get()
                .await?;
            for rule in rules.iter().filter(|rule| same_name(&rule.value, from)) {
                // A course that has a rule for the new name already needs no second one.
                if rules
                    .iter()
                    .any(|other| other.course_id == rule.course_id && other.value == to)
                {
                    continue;
                }
                let held = RuleRow::tenant_id.eq(scope.id()) & RuleRow::id.eq(rule.id);
                update!(RuleRow::query().filter(held) {
                    value: to.to_owned(),
                })
                .await?;
            }

            Ok(())
        })
    }
}
