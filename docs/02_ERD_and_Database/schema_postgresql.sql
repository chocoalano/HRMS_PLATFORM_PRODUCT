-- ============================================================================
-- ENTERPRISE CLOUD HRMS (MEKARI TALENTA-PARITY) - POSTGRESQL 16+ DDL SCHEMA
-- ============================================================================
-- STATUS: TARGET LOGICAL DDL. Bukan migration tenant runtime langsung.
-- Tenant identity/provisioning mengikuti SSO-AUTH. Tabel `companies` di bawah
-- adalah logical company-scope model; bila platform core menjadi owner, physical
-- tenant migration harus memakai opaque platform_company_id dan tidak membuat
-- companies sebagai tenant registry kedua atau menambahkan cross-domain FK.
-- Traceability: docs/01_PRD/Discovery_Requirements_Traceability_100.md

CREATE EXTENSION IF NOT EXISTS "uuid-ossp";
CREATE EXTENSION IF NOT EXISTS "pgcrypto";

-- ============================================================================
-- ENUM DEFINITIONS
-- ============================================================================
CREATE TYPE employment_status_enum AS ENUM ('PROBATION', 'PKWT', 'PKWTT', 'INTERN', 'FREELANCE', 'RESIGNED', 'TERMINATED');
CREATE TYPE movement_type_enum AS ENUM ('HIRED', 'PROMOTION', 'MUTATION', 'DEMOTION', 'CONTRACT_RENEWAL', 'STATUS_CHANGE', 'TERMINATION');
CREATE TYPE attendance_source_enum AS ENUM ('MOBILE_GPS', 'BIOMETRIC_MACHINE', 'WEB_ESS', 'MANUAL_CORRECTION');
CREATE TYPE attendance_status_enum AS ENUM ('PRESENT', 'LATE', 'HALF_DAY', 'ABSENT', 'ON_LEAVE', 'DAY_OFF', 'HOLIDAY');
CREATE TYPE approval_status_enum AS ENUM ('PENDING', 'APPROVED', 'REJECTED', 'CANCELLED');
CREATE TYPE overtime_type_enum AS ENUM ('BEFORE_SHIFT', 'AFTER_SHIFT', 'HOLIDAY_OVERTIME');
CREATE TYPE candidate_stage_enum AS ENUM ('APPLIED', 'SCREENING', 'HR_INTERVIEW', 'USER_INTERVIEW', 'TECHNICAL_TEST', 'OFFERING', 'HIRED', 'REJECTED');
CREATE TYPE goal_type_enum AS ENUM ('KPI', 'OKR');
CREATE TYPE reviewer_rel_enum AS ENUM ('SELF', 'MANAGER', 'PEER', 'SUBORDINATE');

-- ============================================================================
-- 1. CORE HR & ORGANIZATION
-- ============================================================================
CREATE TABLE companies (
    id UUID PRIMARY KEY DEFAULT uuid_generate_v4(),
    name VARCHAR(200) NOT NULL,
    npwp VARCHAR(30) UNIQUE NOT NULL,
    bpjs_tk_code VARCHAR(50),
    bpjs_kes_code VARCHAR(50),
    subscription_tier VARCHAR(50) NOT NULL DEFAULT 'ENTERPRISE',
    settings JSONB NOT NULL DEFAULT '{}'::jsonb,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE TABLE branches (
    id UUID PRIMARY KEY DEFAULT uuid_generate_v4(),
    company_id UUID NOT NULL REFERENCES companies(id) ON DELETE CASCADE,
    code VARCHAR(30) NOT NULL,
    name VARCHAR(150) NOT NULL,
    address TEXT,
    latitude DECIMAL(10, 8) NOT NULL,
    longitude DECIMAL(11, 8) NOT NULL,
    geofence_radius_meters INTEGER NOT NULL DEFAULT 100 CHECK (geofence_radius_meters > 0),
    timezone VARCHAR(50) NOT NULL DEFAULT 'Asia/Jakarta',
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    UNIQUE (company_id, code)
);

CREATE TABLE departments (
    id UUID PRIMARY KEY DEFAULT uuid_generate_v4(),
    company_id UUID NOT NULL REFERENCES companies(id) ON DELETE CASCADE,
    parent_department_id UUID REFERENCES departments(id) ON DELETE SET NULL,
    code VARCHAR(30) NOT NULL,
    name VARCHAR(150) NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    UNIQUE (company_id, code)
);

CREATE TABLE job_positions (
    id UUID PRIMARY KEY DEFAULT uuid_generate_v4(),
    company_id UUID NOT NULL REFERENCES companies(id) ON DELETE CASCADE,
    title VARCHAR(150) NOT NULL,
    job_level INTEGER NOT NULL DEFAULT 1 CHECK (job_level BETWEEN 1 AND 10),
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE TABLE employees (
    id UUID PRIMARY KEY DEFAULT uuid_generate_v4(),
    company_id UUID NOT NULL REFERENCES companies(id) ON DELETE CASCADE,
    employee_code VARCHAR(50) NOT NULL,
    manager_id UUID REFERENCES employees(id) ON DELETE SET NULL,
    branch_id UUID NOT NULL REFERENCES branches(id),
    department_id UUID NOT NULL REFERENCES departments(id),
    job_position_id UUID NOT NULL REFERENCES job_positions(id),
    full_name VARCHAR(200) NOT NULL,
    email VARCHAR(150) UNIQUE NOT NULL,
    phone VARCHAR(30),
    nik_encrypted TEXT NOT NULL,
    npwp_encrypted TEXT,
    bpjs_kes_number VARCHAR(30),
    bpjs_tk_number VARCHAR(30),
    ptkp_status VARCHAR(10) NOT NULL DEFAULT 'TK/0',
    bank_name VARCHAR(100),
    bank_account_encrypted TEXT,
    bank_holder_name VARCHAR(150),
    employment_status employment_status_enum NOT NULL DEFAULT 'PROBATION',
    is_flexible_location BOOLEAN NOT NULL DEFAULT FALSE,
    join_date DATE NOT NULL,
    end_contract_date DATE,
    resign_date DATE,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    UNIQUE (company_id, employee_code)
);

CREATE INDEX idx_employees_company_dept ON employees(company_id, department_id);
CREATE INDEX idx_employees_manager ON employees(manager_id);
CREATE INDEX idx_employees_contract_expiry ON employees(company_id, end_contract_date) WHERE end_contract_date IS NOT NULL;

CREATE TABLE employee_career_histories (
    id UUID PRIMARY KEY DEFAULT uuid_generate_v4(),
    employee_id UUID NOT NULL REFERENCES employees(id) ON DELETE CASCADE,
    movement_type movement_type_enum NOT NULL,
    old_branch_id UUID REFERENCES branches(id),
    new_branch_id UUID REFERENCES branches(id),
    old_department_id UUID REFERENCES departments(id),
    new_department_id UUID REFERENCES departments(id),
    old_position_id UUID REFERENCES job_positions(id),
    new_position_id UUID REFERENCES job_positions(id),
    old_status employment_status_enum,
    new_status employment_status_enum,
    effective_date DATE NOT NULL,
    notes TEXT,
    created_by UUID REFERENCES employees(id),
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE TABLE document_templates (
    id UUID PRIMARY KEY DEFAULT uuid_generate_v4(),
    company_id UUID NOT NULL REFERENCES companies(id) ON DELETE CASCADE,
    name VARCHAR(150) NOT NULL,
    category VARCHAR(50) NOT NULL,
    html_template TEXT NOT NULL,
    requires_esign BOOLEAN NOT NULL DEFAULT FALSE,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE TABLE employee_documents (
    id UUID PRIMARY KEY DEFAULT uuid_generate_v4(),
    employee_id UUID NOT NULL REFERENCES employees(id) ON DELETE CASCADE,
    template_id UUID REFERENCES document_templates(id) ON DELETE SET NULL,
    doc_type VARCHAR(50) NOT NULL,
    title VARCHAR(200) NOT NULL,
    file_url TEXT NOT NULL,
    expiry_date DATE,
    esign_status VARCHAR(30) NOT NULL DEFAULT 'NONE',
    esign_external_id VARCHAR(100),
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE TABLE company_assets (
    id UUID PRIMARY KEY DEFAULT uuid_generate_v4(),
    company_id UUID NOT NULL REFERENCES companies(id) ON DELETE CASCADE,
    employee_id UUID REFERENCES employees(id) ON DELETE SET NULL,
    asset_code VARCHAR(50) NOT NULL,
    category VARCHAR(50) NOT NULL,
    asset_name VARCHAR(150) NOT NULL,
    serial_number VARCHAR(100),
    assigned_date DATE,
    returned_date DATE,
    status VARCHAR(30) NOT NULL DEFAULT 'AVAILABLE',
    UNIQUE (company_id, asset_code)
);

-- ============================================================================
-- 2. TIME, ATTENDANCE, SHIFT & TIME OFF
-- ============================================================================
CREATE TABLE shifts (
    id UUID PRIMARY KEY DEFAULT uuid_generate_v4(),
    company_id UUID NOT NULL REFERENCES companies(id) ON DELETE CASCADE,
    code VARCHAR(30) NOT NULL,
    name VARCHAR(100) NOT NULL,
    start_time TIME NOT NULL,
    end_time TIME NOT NULL,
    break_duration_minutes INTEGER NOT NULL DEFAULT 60,
    late_tolerance_minutes INTEGER NOT NULL DEFAULT 0,
    is_overnight BOOLEAN NOT NULL DEFAULT FALSE,
    UNIQUE (company_id, code)
);

CREATE TABLE employee_schedules (
    id UUID PRIMARY KEY DEFAULT uuid_generate_v4(),
    employee_id UUID NOT NULL REFERENCES employees(id) ON DELETE CASCADE,
    shift_id UUID NOT NULL REFERENCES shifts(id),
    schedule_date DATE NOT NULL,
    is_day_off BOOLEAN NOT NULL DEFAULT FALSE,
    is_national_holiday BOOLEAN NOT NULL DEFAULT FALSE,
    UNIQUE (employee_id, schedule_date)
);

CREATE INDEX idx_schedules_emp_date ON employee_schedules(employee_id, schedule_date);

CREATE TABLE attendance_logs (
    id UUID PRIMARY KEY DEFAULT uuid_generate_v4(),
    employee_id UUID NOT NULL REFERENCES employees(id) ON DELETE CASCADE,
    schedule_id UUID REFERENCES employee_schedules(id),
    attendance_date DATE NOT NULL,
    clock_in_time TIMESTAMPTZ,
    clock_in_lat DECIMAL(10, 8),
    clock_in_lng DECIMAL(11, 8),
    clock_in_photo_url TEXT,
    clock_in_source attendance_source_enum NOT NULL DEFAULT 'MOBILE_GPS',
    clock_out_time TIMESTAMPTZ,
    clock_out_lat DECIMAL(10, 8),
    clock_out_lng DECIMAL(11, 8),
    clock_out_photo_url TEXT,
    late_minutes INTEGER NOT NULL DEFAULT 0,
    early_leave_minutes INTEGER NOT NULL DEFAULT 0,
    work_duration_minutes INTEGER NOT NULL DEFAULT 0,
    status attendance_status_enum NOT NULL DEFAULT 'PRESENT',
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    UNIQUE (employee_id, attendance_date)
);

CREATE TABLE time_off_policies (
    id UUID PRIMARY KEY DEFAULT uuid_generate_v4(),
    company_id UUID NOT NULL REFERENCES companies(id) ON DELETE CASCADE,
    code VARCHAR(30) NOT NULL,
    name VARCHAR(100) NOT NULL,
    is_paid BOOLEAN NOT NULL DEFAULT TRUE,
    default_annual_quota DECIMAL(5, 2) NOT NULL DEFAULT 12.00,
    accrual_method VARCHAR(30) NOT NULL DEFAULT 'UPFRONT',
    min_service_months INTEGER NOT NULL DEFAULT 12,
    allow_carry_over BOOLEAN NOT NULL DEFAULT FALSE,
    max_carry_over_days DECIMAL(5, 2) DEFAULT 0,
    carry_over_expiry_month INTEGER DEFAULT 3,
    UNIQUE (company_id, code)
);

CREATE TABLE time_off_balances (
    id UUID PRIMARY KEY DEFAULT uuid_generate_v4(),
    employee_id UUID NOT NULL REFERENCES employees(id) ON DELETE CASCADE,
    policy_id UUID NOT NULL REFERENCES time_off_policies(id) ON DELETE CASCADE,
    period_year INTEGER NOT NULL,
    initial_quota DECIMAL(5, 2) NOT NULL DEFAULT 0,
    accrued_quota DECIMAL(5, 2) NOT NULL DEFAULT 0,
    used_quota DECIMAL(5, 2) NOT NULL DEFAULT 0,
    expired_quota DECIMAL(5, 2) NOT NULL DEFAULT 0,
    UNIQUE (employee_id, policy_id, period_year)
);

CREATE TABLE time_off_requests (
    id UUID PRIMARY KEY DEFAULT uuid_generate_v4(),
    employee_id UUID NOT NULL REFERENCES employees(id) ON DELETE CASCADE,
    policy_id UUID NOT NULL REFERENCES time_off_policies(id),
    start_date DATE NOT NULL,
    end_date DATE NOT NULL,
    total_days DECIMAL(4, 2) NOT NULL,
    is_half_day BOOLEAN NOT NULL DEFAULT FALSE,
    reason TEXT NOT NULL,
    attachment_url TEXT,
    status approval_status_enum NOT NULL DEFAULT 'PENDING',
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE TABLE overtime_requests (
    id UUID PRIMARY KEY DEFAULT uuid_generate_v4(),
    employee_id UUID NOT NULL REFERENCES employees(id) ON DELETE CASCADE,
    overtime_date DATE NOT NULL,
    overtime_type overtime_type_enum NOT NULL,
    start_time TIMESTAMPTZ NOT NULL,
    end_time TIMESTAMPTZ NOT NULL,
    actual_minutes INTEGER NOT NULL CHECK (actual_minutes > 0),
    multiplier_hours DECIMAL(6, 2) NOT NULL,
    reason TEXT NOT NULL,
    status approval_status_enum NOT NULL DEFAULT 'PENDING',
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

-- ============================================================================
-- 3. ESS FINANCIALS & COMMUNICATION
-- ============================================================================
CREATE TABLE reimbursement_policies (
    id UUID PRIMARY KEY DEFAULT uuid_generate_v4(),
    company_id UUID NOT NULL REFERENCES companies(id) ON DELETE CASCADE,
    category_name VARCHAR(100) NOT NULL,
    max_limit_per_claim DECIMAL(15, 2),
    max_limit_per_year DECIMAL(15, 2),
    eligible_job_levels JSONB NOT NULL DEFAULT '[]'::jsonb
);

CREATE TABLE reimbursements (
    id UUID PRIMARY KEY DEFAULT uuid_generate_v4(),
    employee_id UUID NOT NULL REFERENCES employees(id) ON DELETE CASCADE,
    policy_id UUID NOT NULL REFERENCES reimbursement_policies(id),
    transaction_date DATE NOT NULL,
    claimed_amount DECIMAL(15, 2) NOT NULL CHECK (claimed_amount > 0),
    approved_amount DECIMAL(15, 2),
    receipt_url TEXT NOT NULL,
    description TEXT,
    status approval_status_enum NOT NULL DEFAULT 'PENDING',
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE TABLE cash_advances (
    id UUID PRIMARY KEY DEFAULT uuid_generate_v4(),
    employee_id UUID NOT NULL REFERENCES employees(id) ON DELETE CASCADE,
    principal_amount DECIMAL(15, 2) NOT NULL CHECK (principal_amount > 0),
    tenor_months INTEGER NOT NULL CHECK (tenor_months BETWEEN 1 AND 24),
    reason TEXT NOT NULL,
    status approval_status_enum NOT NULL DEFAULT 'PENDING',
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE TABLE cash_advance_installments (
    id UUID PRIMARY KEY DEFAULT uuid_generate_v4(),
    cash_advance_id UUID NOT NULL REFERENCES cash_advances(id) ON DELETE CASCADE,
    installment_number INTEGER NOT NULL,
    cutoff_period VARCHAR(7) NOT NULL, -- Format YYYY-MM
    installment_amount DECIMAL(15, 2) NOT NULL,
    is_deducted BOOLEAN NOT NULL DEFAULT FALSE
);

CREATE TABLE payslips (
    id UUID PRIMARY KEY DEFAULT uuid_generate_v4(),
    employee_id UUID NOT NULL REFERENCES employees(id) ON DELETE CASCADE,
    period_year INTEGER NOT NULL,
    period_month INTEGER NOT NULL CHECK (period_month BETWEEN 1 AND 12),
    gross_income_encrypted TEXT NOT NULL,
    net_pay_encrypted TEXT NOT NULL,
    payslip_pdf_url TEXT NOT NULL,
    tax_1721a1_pdf_url TEXT,
    published_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    UNIQUE (employee_id, period_year, period_month)
);

CREATE TABLE announcements (
    id UUID PRIMARY KEY DEFAULT uuid_generate_v4(),
    company_id UUID NOT NULL REFERENCES companies(id) ON DELETE CASCADE,
    author_id UUID NOT NULL REFERENCES employees(id),
    title VARCHAR(250) NOT NULL,
    content TEXT NOT NULL,
    target_branches JSONB NOT NULL DEFAULT '[]'::jsonb,
    target_departments JSONB NOT NULL DEFAULT '[]'::jsonb,
    published_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE TABLE announcement_reads (
    announcement_id UUID NOT NULL REFERENCES announcements(id) ON DELETE CASCADE,
    employee_id UUID NOT NULL REFERENCES employees(id) ON DELETE CASCADE,
    read_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    PRIMARY KEY (announcement_id, employee_id)
);

-- ============================================================================
-- 4. RECRUITMENT (ATS) & ONBOARDING
-- ============================================================================
CREATE TABLE job_requisitions (
    id UUID PRIMARY KEY DEFAULT uuid_generate_v4(),
    company_id UUID NOT NULL REFERENCES companies(id) ON DELETE CASCADE,
    department_id UUID NOT NULL REFERENCES departments(id),
    job_position_id UUID NOT NULL REFERENCES job_positions(id),
    title VARCHAR(200) NOT NULL,
    headcount_needed INTEGER NOT NULL DEFAULT 1,
    job_description TEXT,
    status VARCHAR(30) NOT NULL DEFAULT 'OPEN',
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE TABLE candidates (
    id UUID PRIMARY KEY DEFAULT uuid_generate_v4(),
    requisition_id UUID NOT NULL REFERENCES job_requisitions(id) ON DELETE CASCADE,
    full_name VARCHAR(200) NOT NULL,
    email VARCHAR(150) NOT NULL,
    phone VARCHAR(30),
    resume_url TEXT NOT NULL,
    pipeline_stage candidate_stage_enum NOT NULL DEFAULT 'APPLIED',
    evaluations JSONB NOT NULL DEFAULT '[]'::jsonb,
    converted_employee_id UUID REFERENCES employees(id) ON DELETE SET NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE TABLE onboarding_tasks (
    id UUID PRIMARY KEY DEFAULT uuid_generate_v4(),
    employee_id UUID NOT NULL REFERENCES employees(id) ON DELETE CASCADE,
    assigned_department VARCHAR(30) NOT NULL,
    task_title VARCHAR(200) NOT NULL,
    due_date DATE NOT NULL,
    is_completed BOOLEAN NOT NULL DEFAULT FALSE,
    completed_at TIMESTAMPTZ
);

-- ============================================================================
-- 5. PERFORMANCE MANAGEMENT & LMS
-- ============================================================================
CREATE TABLE performance_cycles (
    id UUID PRIMARY KEY DEFAULT uuid_generate_v4(),
    company_id UUID NOT NULL REFERENCES companies(id) ON DELETE CASCADE,
    name VARCHAR(150) NOT NULL,
    start_date DATE NOT NULL,
    end_date DATE NOT NULL,
    kpi_weight DECIMAL(5, 2) NOT NULL DEFAULT 70.00,
    competency_360_weight DECIMAL(5, 2) NOT NULL DEFAULT 30.00,
    status VARCHAR(30) NOT NULL DEFAULT 'ACTIVE'
);

CREATE TABLE employee_goals (
    id UUID PRIMARY KEY DEFAULT uuid_generate_v4(),
    cycle_id UUID NOT NULL REFERENCES performance_cycles(id) ON DELETE CASCADE,
    employee_id UUID NOT NULL REFERENCES employees(id) ON DELETE CASCADE,
    goal_type goal_type_enum NOT NULL DEFAULT 'KPI',
    title VARCHAR(250) NOT NULL,
    weight_percentage DECIMAL(5, 2) NOT NULL,
    target_value DECIMAL(15, 2) NOT NULL,
    actual_value DECIMAL(15, 2) DEFAULT 0,
    achieved_score DECIMAL(5, 2) DEFAULT 0
);

CREATE TABLE appraisal_360_reviews (
    id UUID PRIMARY KEY DEFAULT uuid_generate_v4(),
    cycle_id UUID NOT NULL REFERENCES performance_cycles(id) ON DELETE CASCADE,
    reviewee_id UUID NOT NULL REFERENCES employees(id) ON DELETE CASCADE,
    reviewer_id UUID NOT NULL REFERENCES employees(id) ON DELETE CASCADE,
    relationship reviewer_rel_enum NOT NULL,
    competency_ratings JSONB NOT NULL DEFAULT '{}'::jsonb,
    weighted_score DECIMAL(5, 2) NOT NULL DEFAULT 0,
    is_anonymous BOOLEAN NOT NULL DEFAULT TRUE,
    submitted_at TIMESTAMPTZ
);

CREATE TABLE one_on_one_meetings (
    id UUID PRIMARY KEY DEFAULT uuid_generate_v4(),
    manager_id UUID NOT NULL REFERENCES employees(id) ON DELETE CASCADE,
    employee_id UUID NOT NULL REFERENCES employees(id) ON DELETE CASCADE,
    meeting_date TIMESTAMPTZ NOT NULL,
    agenda TEXT,
    discussion_notes TEXT,
    action_items JSONB NOT NULL DEFAULT '[]'::jsonb
);

CREATE TABLE lms_courses (
    id UUID PRIMARY KEY DEFAULT uuid_generate_v4(),
    company_id UUID NOT NULL REFERENCES companies(id) ON DELETE CASCADE,
    title VARCHAR(200) NOT NULL,
    description TEXT,
    target_job_levels JSONB NOT NULL DEFAULT '[]'::jsonb,
    passing_score INTEGER NOT NULL DEFAULT 75,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE TABLE lms_enrollments (
    id UUID PRIMARY KEY DEFAULT uuid_generate_v4(),
    course_id UUID NOT NULL REFERENCES lms_courses(id) ON DELETE CASCADE,
    employee_id UUID NOT NULL REFERENCES employees(id) ON DELETE CASCADE,
    progress_percentage INTEGER NOT NULL DEFAULT 0 CHECK (progress_percentage BETWEEN 0 AND 100),
    quiz_score INTEGER,
    status VARCHAR(30) NOT NULL DEFAULT 'IN_PROGRESS',
    certificate_url TEXT,
    UNIQUE (course_id, employee_id)
);

-- ============================================================================
-- 6. GOVERNANCE, APPROVAL ENGINE & PAYROLL SYNC BRIDGE
-- ============================================================================
CREATE TABLE approval_workflows (
    id UUID PRIMARY KEY DEFAULT uuid_generate_v4(),
    company_id UUID NOT NULL REFERENCES companies(id) ON DELETE CASCADE,
    module_type VARCHAR(50) NOT NULL,
    rules_config JSONB NOT NULL
);

CREATE TABLE approval_logs (
    id UUID PRIMARY KEY DEFAULT uuid_generate_v4(),
    reference_type VARCHAR(50) NOT NULL,
    reference_id UUID NOT NULL,
    step_order INTEGER NOT NULL,
    approver_id UUID NOT NULL REFERENCES employees(id),
    action approval_status_enum NOT NULL,
    comment TEXT,
    acted_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE INDEX idx_approval_logs_ref ON approval_logs(reference_type, reference_id);

CREATE TABLE payroll_cutoff_periods (
    id UUID PRIMARY KEY DEFAULT uuid_generate_v4(),
    company_id UUID NOT NULL REFERENCES companies(id) ON DELETE CASCADE,
    cutoff_period VARCHAR(7) NOT NULL, -- YYYY-MM
    start_date DATE NOT NULL,
    end_date DATE NOT NULL,
    is_locked BOOLEAN NOT NULL DEFAULT FALSE,
    locked_at TIMESTAMPTZ,
    UNIQUE (company_id, cutoff_period)
);

CREATE TABLE payroll_sync_variables (
    id UUID PRIMARY KEY DEFAULT uuid_generate_v4(),
    cutoff_period_id UUID NOT NULL REFERENCES payroll_cutoff_periods(id) ON DELETE CASCADE,
    employee_id UUID NOT NULL REFERENCES employees(id) ON DELETE CASCADE,
    total_working_days INTEGER NOT NULL DEFAULT 0,
    total_present_days INTEGER NOT NULL DEFAULT 0,
    total_late_minutes INTEGER NOT NULL DEFAULT 0,
    total_unpaid_leave_days DECIMAL(5, 2) NOT NULL DEFAULT 0,
    total_overtime_multiplier_hours DECIMAL(6, 2) NOT NULL DEFAULT 0,
    total_approved_reimbursement DECIMAL(15, 2) NOT NULL DEFAULT 0,
    total_cash_advance_deduction DECIMAL(15, 2) NOT NULL DEFAULT 0,
    prorata_factor DECIMAL(6, 4) NOT NULL DEFAULT 1.0000,
    synced_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    UNIQUE (cutoff_period_id, employee_id)
);

CREATE TABLE audit_logs (
    id UUID PRIMARY KEY DEFAULT uuid_generate_v4(),
    company_id UUID NOT NULL REFERENCES companies(id) ON DELETE CASCADE,
    actor_employee_id UUID REFERENCES employees(id),
    action VARCHAR(30) NOT NULL,
    entity_name VARCHAR(100) NOT NULL,
    entity_id UUID NOT NULL,
    old_values JSONB,
    new_values JSONB,
    ip_address INET,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE INDEX idx_audit_logs_company_time ON audit_logs(company_id, created_at DESC);

-- ============================================================================
-- CANONICAL TENANCY / INTEGRATION CONTROL PLANE
-- ============================================================================
-- The SSO-AUTH provisioner creates the database, owner/runtime roles, `core`
-- schema, `hrms` schema, privileges, LOGIN/NOLOGIN state, and tenant marker.
-- HRMS never creates a tenant from request input and never creates a second
-- tenant registry. Cross-database references are opaque IDs, not foreign keys.

-- tenancy.tenant_identity (tenant_id uuid, database_id, identity_version, created_at) is created
-- and owned by the SSO-AUTH provisioner, outside the `hrms` schema. HRMS may only read it.

CREATE TABLE tenant_policy_versions (
    id UUID PRIMARY KEY DEFAULT uuid_generate_v4(),
    policy_type VARCHAR(80) NOT NULL,
    scope_type VARCHAR(40) NOT NULL,
    scope_id UUID,
    version INTEGER NOT NULL,
    effective_from DATE NOT NULL,
    effective_to DATE,
    config JSONB NOT NULL DEFAULT '{}'::jsonb,
    approved_by_sub VARCHAR(255),
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    UNIQUE (policy_type, scope_type, scope_id, version),
    CHECK (effective_to IS NULL OR effective_to >= effective_from)
);

-- Employee login access. The runtime form is database/tenant/0002_create_employee_access.sql
-- (bigint ids). "Active" is not stored: it is an employee whose user_id is linked.
CREATE TABLE employee_access (
    id UUID PRIMARY KEY DEFAULT uuid_generate_v4(),
    employee_id UUID NOT NULL UNIQUE REFERENCES employees(id) ON DELETE CASCADE,
    email VARCHAR(255) NOT NULL,
    sub VARCHAR(255),
    status VARCHAR(32) NOT NULL CHECK (status IN ('invited', 'failed', 'revoking', 'revoked', 'revoke_failed')),
    message VARCHAR(255),
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE TABLE data_access_events (
    id UUID PRIMARY KEY DEFAULT uuid_generate_v4(),
    audit_log_id UUID REFERENCES audit_logs(id),
    actor_sub VARCHAR(255),
    purpose VARCHAR(120) NOT NULL,
    fields JSONB NOT NULL DEFAULT '[]'::jsonb,
    export_id UUID,
    destination VARCHAR(255),
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE TABLE outbox_events (
    event_id UUID PRIMARY KEY,
    event_type VARCHAR(160) NOT NULL,
    schema_version VARCHAR(30) NOT NULL,
    tenant_public_id UUID NOT NULL,
    entity_id UUID,
    correlation_id UUID,
    causation_id UUID,
    payload JSONB NOT NULL,
    occurred_at TIMESTAMPTZ NOT NULL,
    published_at TIMESTAMPTZ,
    attempts INTEGER NOT NULL DEFAULT 0,
    last_error TEXT
);

CREATE TABLE inbox_events (
    event_id UUID NOT NULL,
    consumer VARCHAR(120) NOT NULL,
    status VARCHAR(30) NOT NULL DEFAULT 'RECEIVED',
    received_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    processed_at TIMESTAMPTZ,
    error TEXT,
    PRIMARY KEY (event_id, consumer)
);

-- Applied tenant migrations are recorded by SSO-AUTH in platform.schema_migrations.

CREATE INDEX idx_outbox_pending ON outbox_events (occurred_at)
    WHERE published_at IS NULL;
CREATE INDEX idx_inbox_status ON inbox_events (status, received_at);
CREATE INDEX idx_access_events_time ON data_access_events (created_at DESC);

-- Audit rows are append-only. Corrections use a compensating event.
CREATE OR REPLACE FUNCTION prevent_audit_log_mutation()
RETURNS TRIGGER
LANGUAGE plpgsql
AS $$
BEGIN
    RAISE EXCEPTION 'audit_logs is append-only';
END;
$$;

CREATE TRIGGER audit_logs_append_only
BEFORE UPDATE OR DELETE ON audit_logs
FOR EACH ROW EXECUTE FUNCTION prevent_audit_log_mutation();

-- Operational contract, executed by SSO-AUTH rather than the HRMS runtime:
--   1. Create database and owner role; REVOKE CONNECT FROM PUBLIC.
--   2. Verify tenancy.tenant_identity against the immutable SSO tenant UUID.
--   3. Apply database/tenant/*.sql (not this logical file) through TENANCY_APP_MIGRATIONS.
--   4. Create `<prefix>_t<uuid_hex>_hrms` with least privilege.
--   5. Apply LOGIN/NOLOGIN for Active/Suspended/Disabled state.
--   6. Record checksum and run smoke tests; failure is retryable and does not
--      delete an already-created tenant database.
