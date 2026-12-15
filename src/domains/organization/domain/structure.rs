//! What a company is made of: the places people work, its departments and its positions.

/// A branch of a company, as the platform keeps it. HRMS only reads these.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Branch {
    pub id: u64,
    pub company: String,
    pub name: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Department {
    pub id: u64,
    pub code: String,
    pub name: String,
    pub parent_id: Option<u64>,
    /// The employee who heads it.
    pub head_employee_id: Option<u64>,
    pub archived: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Position {
    pub id: u64,
    pub code: String,
    pub title: String,
    /// The higher, the more senior.
    pub level: i64,
    pub department_id: Option<u64>,
    /// How many may hold it, when the company plans that.
    pub quota: Option<i64>,
    pub archived: bool,
}

/// What is written about a department.
#[derive(Clone, Debug)]
pub struct DepartmentDetails {
    pub code: String,
    pub name: String,
    pub parent_id: Option<u64>,
    pub head_employee_id: Option<u64>,
}

#[derive(Clone, Debug)]
pub struct PositionDetails {
    pub code: String,
    pub title: String,
    pub level: i64,
    pub department_id: Option<u64>,
    pub quota: Option<i64>,
}
