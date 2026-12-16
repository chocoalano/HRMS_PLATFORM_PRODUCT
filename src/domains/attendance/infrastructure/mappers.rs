//! Rows as the domain reads them.

use super::records::{
    AttendanceCorrection, AttendanceMachine, AttendanceSite, KioskDevice, MachineLogProfile, Punch as PunchRow,
    RosterEntry as EntryRow, Shift as ShiftRow, ShiftSwap, SiteAssignment,
};
use crate::domains::attendance::domain::{
    Assignment, Connection, Correction, FaceEvidence, Hours, Kiosk, LogProfile, Machine, Point, Punch, Push,
    RosterEntry, Shift, ShiftDetails, Site, SiteDetails, SiteNetwork, Swap, SwapSide,
};

impl From<AttendanceSite> for Site {
    fn from(row: AttendanceSite) -> Self {
        Self {
            id: row.id,
            details: SiteDetails {
                name: row.name,
                branch_id: row.branch_id,
                point: Point {
                    latitude: row.latitude,
                    longitude: row.longitude,
                },
                radius_m: row.radius_m.unsigned_abs(),
                zone: row.zone,
                network: SiteNetwork {
                    addresses: row.allowed_networks.unwrap_or_default(),
                    wifi: row.wifi_networks.map(|wifi| wifi.0).unwrap_or_default(),
                    rule: row.network_rule,
                },
            },
            archived: row.archived_at.is_some(),
        }
    }
}

impl From<SiteAssignment> for Assignment {
    fn from(row: SiteAssignment) -> Self {
        Self {
            id: row.id,
            employee_id: row.employee_id,
            site_id: row.site_id,
            flexible: row.flexible,
            starts_on: row.starts_on,
            ends_on: row.ends_on,
        }
    }
}

/// Minutes of a day, which are written from the same type they are read into.
fn minutes(stored: i32) -> u16 {
    u16::try_from(stored).unwrap_or_default()
}

impl From<ShiftRow> for Shift {
    fn from(row: ShiftRow) -> Self {
        Self {
            id: row.id,
            details: ShiftDetails {
                code: row.code,
                name: row.name,
                hours: Hours {
                    start_minute: minutes(row.start_minute),
                    end_minute: minutes(row.end_minute),
                    break_minutes: minutes(row.break_minutes),
                    tolerance_minutes: minutes(row.tolerance_minutes),
                },
            },
            archived: row.archived_at.is_some(),
        }
    }
}

impl From<EntryRow> for RosterEntry {
    fn from(row: EntryRow) -> Self {
        let hours = row.start_minute.zip(row.end_minute).map(|(start, end)| Hours {
            start_minute: minutes(start),
            end_minute: minutes(end),
            break_minutes: minutes(row.break_minutes),
            tolerance_minutes: minutes(row.tolerance_minutes),
        });

        Self {
            id: row.id,
            employee_id: row.employee_id,
            work_date: row.work_date,
            shift_id: row.shift_id,
            hours,
            alerted: row.alerted_at.is_some(),
        }
    }
}

impl From<PunchRow> for Punch {
    fn from(row: PunchRow) -> Self {
        Self {
            id: row.id,
            employee_id: row.employee_id,
            direction: row.direction,
            source: row.source,
            received_at: row.received_at,
            arrived_at: row.created_at,
            device_at: row.device_at,
            work_date: row.work_date,
            roster_entry_id: row.roster_entry_id,
            site_id: row.site_id,
            point: Point {
                latitude: row.latitude,
                longitude: row.longitude,
            },
            accuracy_m: row.accuracy_m,
            distance_m: row.distance_m.unsigned_abs(),
            outside: row.outside,
            unscheduled: row.unscheduled,
            low_accuracy: row.low_accuracy,
            mocked: row.mocked,
            connection: Connection {
                ip: row.ip.and_then(|ip| ip.parse().ok()),
                ssid: row.wifi_ssid,
                bssid: row.wifi_bssid,
            },
            on_network: row.on_network,
            kiosk_id: row.kiosk_id,
            face: row.face_status.map(|status| FaceEvidence {
                status,
                similarity: row.face_similarity,
            }),
            reason: row.reason,
            review: row.review,
            selfie_path: row.selfie_path,
            client_key: row.client_key,
        }
    }
}

impl From<AttendanceMachine> for Machine {
    fn from(row: AttendanceMachine) -> Self {
        Self {
            id: row.id,
            name: row.name,
            site_id: row.site_id,
            secret: row.secret.into_inner(),
            last_seen_at: row.last_seen_at,
            archived: row.archived_at.is_some(),
            push: row.serial_number.map(|serial| Push {
                serial,
                networks: row.allowed_networks.unwrap_or_default(),
                reads_status: row.reads_status,
                stamp: row.upload_stamp,
                unknown_pins: row.unknown_pins.map(|pins| pins.0).unwrap_or_default(),
                clock_set_at: row.clock_set_at,
                resend: row.resend_asked,
            }),
        }
    }
}

impl From<KioskDevice> for Kiosk {
    fn from(row: KioskDevice) -> Self {
        Self {
            id: row.id,
            name: row.name,
            site_id: row.site_id,
            face_policy: row.face_policy,
            last_seen_at: row.last_seen_at,
            archived: row.archived_at.is_some(),
        }
    }
}

impl From<MachineLogProfile> for LogProfile {
    fn from(row: MachineLogProfile) -> Self {
        Self {
            id: row.id,
            name: row.name,
            mapping: row.mapping.0,
        }
    }
}

impl From<ShiftSwap> for Swap {
    fn from(row: ShiftSwap) -> Self {
        Self {
            id: row.id,
            requester: SwapSide {
                employee_id: row.requester_id,
                entry_id: row.requester_entry_id,
                date: row.requester_date,
            },
            colleague: SwapSide {
                employee_id: row.colleague_id,
                entry_id: row.colleague_entry_id,
                date: row.colleague_date,
            },
            reason: row.reason,
            status: row.status,
            requested_by_sub: row.requested_by_sub,
            note: row.decision_note,
        }
    }
}

impl From<AttendanceCorrection> for Correction {
    fn from(row: AttendanceCorrection) -> Self {
        Self {
            id: row.id,
            employee_id: row.employee_id,
            work_date: row.work_date,
            roster_entry_id: row.roster_entry_id,
            clock_in: row.clock_in,
            clock_out: row.clock_out,
            reason: row.reason,
            evidence_path: row.evidence_path,
            evidence_name: row.evidence_name,
            status: row.status,
            requested_by_sub: row.requested_by_sub,
            decided_at: row.decided_at,
            note: row.decision_note,
        }
    }
}
