//! Why a certification, an owner, a setting or a reading was not taken.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AnalyticsRefusal {
    /// A key the catalog does not have.
    UnknownMetric,
    /// Certifying waits for someone to answer for the metric.
    NeedsOwner,
    /// The owner may not certify what they own, unless they are the only one who could.
    OwnerIsCertifier,
    /// The owner holds no analytics permission in this tenant.
    UnknownOwner,
    /// Money and the law are certified against a figure the company holds, and the note says which.
    NeedsValidationNote,
    NoteTooLong,
    BadPrivacyThreshold,
    BadRetention,
    /// The person holds no analytics view here, or may not sign in now.
    NotAllowed,
    /// What is asked for is narrower than the person's view can answer.
    BeyondScope,
    /// A dataset nobody publishes.
    UnknownDataset,
    /// A filter names a field the dataset does not offer.
    UnknownField,
    /// A filter whose value is not of the field's kind.
    BadFilter,
    /// More rows than the dataset allows in one reading.
    TooManyRows,
    /// Money and the law are not shown as figures until the tenant has certified them.
    NotCertified,
    /// The metric rests on a dataset that is not published yet.
    NotComputable,
}

impl AnalyticsRefusal {
    pub const fn message(self) -> &'static str {
        match self {
            Self::UnknownMetric => "Metrik tidak dikenal.",
            Self::NeedsOwner => "Tetapkan pemilik metrik sebelum mensertifikasinya.",
            Self::OwnerIsCertifier => "Pemilik metrik tidak boleh mensertifikasi metriknya sendiri.",
            Self::UnknownOwner => "Pemilik harus orang yang memegang izin analytics di organisasi ini.",
            Self::NeedsValidationNote => "Isi catatan validasi: angka ini dicocokkan dengan apa.",
            Self::NoteTooLong => "Catatan validasi terlalu panjang.",
            Self::BadPrivacyThreshold => "Ambang privasi harus antara 3 dan 50 orang.",
            Self::BadRetention => "Masa simpan keluaran harus antara 1 dan 30 hari.",
            Self::NotAllowed => "Anda tidak punya akses ke analytics.",
            Self::BeyondScope => "Angka ini di luar lingkup tampilan Anda.",
            Self::UnknownDataset => "Dataset tidak dikenal.",
            Self::UnknownField => "Bidang tidak ada pada dataset ini.",
            Self::BadFilter => "Nilai filter tidak sesuai dengan jenis bidangnya.",
            Self::TooManyRows => "Hasilnya terlalu banyak: persempit rentang atau filter.",
            Self::NotCertified => "Angka ini baru tampil setelah metriknya disertifikasi.",
            Self::NotComputable => "Metrik ini belum bisa dihitung: datasetnya belum diterbitkan.",
        }
    }
}
