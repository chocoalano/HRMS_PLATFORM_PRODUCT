<script setup lang="ts">
import { ChartColumnIcon } from '@lucide/vue';
import { computed, ref } from 'vue';

import PageHeader from '@/shared/components/layout/PageHeader.vue';
import { Badge } from '@/shared/components/ui/badge';
import { Empty, EmptyDescription, EmptyHeader, EmptyMedia, EmptyTitle } from '@/shared/components/ui/empty';
import { Input } from '@/shared/components/ui/input';
import { Tabs, TabsContent, TabsList, TabsTrigger } from '@/shared/components/ui/tabs';
import { formatDate } from '@/shared/lib/format';
import { lmsRoutes } from '../../api/lms';
import ReportSection from '../../components/ReportSection.vue';
import { formatDuration, standingLabels } from '../../schemas/lms';
import type { Report } from '../../types/lms';

const props = defineProps<{ company: boolean; has_audience: boolean; report: Report }>();

/** The most records the page lists at once; the CSV holds them all. */
const SHOWN = 100;
const search = ref('');
const matching = computed(() => {
    const word = search.value.trim().toLowerCase();

    return props.report.records.filter((one) =>
        `${one.name} ${one.number} ${one.course} ${one.department ?? ''} ${one.branch ?? ''}`
            .toLowerCase()
            .includes(word),
    );
});

const department = (name: string | null) => name ?? 'Tanpa departemen';
const rate = (value: number | null) => (value === null ? 'belum ada' : `${value}%`);
const expiry = (days: number) => {
    if (days < 0) return `berakhir ${-days} hari lalu`;

    return days === 0 ? 'berakhir hari ini' : `berakhir dalam ${days} hari`;
};

const guide = {
    id: 'lms-reports',
    tour: [{ target: 'bagian', title: 'Bagian laporan', text: 'Pilih laporannya; tiap bagian bisa diunduh CSV.' }],
    steps: [
        'Penyelesaian memakai penugasan terbaru tiap orang, hanya yang masih bekerja.',
        'Bukti pelatihan memuat setiap penugasan, termasuk yang sudah keluar.',
        'Tekan CSV untuk mengunduh bagian itu. Setiap unduhan dicatat.',
    ],
};
</script>

<template>
    <PageHeader
        :guide="guide"
        title="Laporan belajar"
        :description="company ? 'Seluruh perusahaan.' : 'Tim Anda hari ini.'"
    />

    <Empty v-if="!has_audience" data-tour="bagian">
        <EmptyHeader>
            <EmptyMedia variant="icon"><ChartColumnIcon /></EmptyMedia>
            <EmptyTitle>Belum ada yang bisa dilaporkan</EmptyTitle>
            <EmptyDescription>
                Laporan tim muncul bila struktur pelaporan menunjuk Anda sebagai atasan.
            </EmptyDescription>
        </EmptyHeader>
    </Empty>

    <Tabs v-else default-value="kursus" class="min-w-0">
        <TabsList data-tour="bagian" class="mb-4 h-auto! max-w-full flex-wrap justify-start">
            <TabsTrigger value="kursus">Kursus</TabsTrigger>
            <TabsTrigger value="kuis">Kuis</TabsTrigger>
            <TabsTrigger value="karyawan">Karyawan</TabsTrigger>
            <TabsTrigger value="departemen">Departemen</TabsTrigger>
            <TabsTrigger value="bukti">Bukti pelatihan</TabsTrigger>
            <TabsTrigger value="sertifikat">Sertifikat</TabsTrigger>
        </TabsList>

        <TabsContent value="kursus">
            <ReportSection
                title="Penyelesaian per kursus"
                :file="lmsRoutes.report('courses')"
                :empty="!report.courses.length"
            >
                <ul class="divide-y">
                    <li v-for="one in report.courses" :key="one.course_id" class="flex flex-col py-2">
                        <span class="font-medium wrap-break-word">{{ one.title }}</span>
                        <span class="text-sm text-muted-foreground">
                            {{ one.completed }} dari {{ one.assigned }} selesai ({{ rate(one.rate) }}) ·
                            {{ one.overdue }} terlambat
                        </span>
                    </li>
                </ul>
            </ReportSection>
        </TabsContent>

        <TabsContent value="kuis">
            <ReportSection title="Skor kuis" :file="lmsRoutes.report('quizzes')" :empty="!report.quizzes.length">
                <ul class="divide-y">
                    <li v-for="one in report.quizzes" :key="one.course_id" class="flex flex-col py-2">
                        <span class="font-medium wrap-break-word">{{ one.title }}</span>
                        <span class="text-sm text-muted-foreground">
                            {{ one.passed }} dari {{ one.takers }} lulus ({{ rate(one.pass_rate) }}) · rata-rata nilai
                            terbaik {{ one.average }}% · {{ one.attempts }} percobaan
                        </span>
                    </li>
                </ul>
            </ReportSection>
        </TabsContent>

        <TabsContent value="karyawan">
            <ReportSection
                title="Waktu belajar dan penyelesaian per karyawan"
                :file="lmsRoutes.report('people')"
                :empty="!report.people.length"
            >
                <ul class="divide-y">
                    <li v-for="one in report.people" :key="one.employee_id" class="flex flex-col py-2">
                        <span class="font-medium wrap-break-word">
                            {{ one.name }}
                            <span class="font-normal text-muted-foreground">({{ one.number }})</span>
                        </span>
                        <span class="text-sm wrap-break-word text-muted-foreground">
                            {{ department(one.department) }} · {{ one.completed }} dari {{ one.assigned }} selesai ·
                            {{ one.overdue }} terlambat · waktu belajar {{ formatDuration(one.seconds) }}
                            <template v-if="one.left"> · sudah keluar</template>
                        </span>
                    </li>
                </ul>
            </ReportSection>
        </TabsContent>

        <TabsContent value="departemen">
            <ReportSection
                title="Per departemen"
                :file="lmsRoutes.report('departments')"
                :empty="!report.departments.length"
            >
                <ul class="divide-y">
                    <li v-for="one in report.departments" :key="one.department ?? ''" class="flex flex-col py-2">
                        <span class="font-medium wrap-break-word">{{ department(one.department) }}</span>
                        <span class="text-sm text-muted-foreground">
                            {{ one.people }} orang · {{ one.completed }} dari {{ one.assigned }} selesai ({{
                                rate(one.rate)
                            }}) · waktu belajar {{ formatDuration(one.seconds) }}, rata-rata
                            {{ formatDuration(one.average_seconds) }}
                        </span>
                    </li>
                </ul>
            </ReportSection>
        </TabsContent>

        <TabsContent value="bukti">
            <ReportSection
                title="Bukti pelatihan"
                hint="Setiap penugasan, untuk ditunjukkan saat audit."
                :file="lmsRoutes.report('records')"
                :empty="!report.records.length"
            >
                <Input
                    v-model="search"
                    type="search"
                    aria-label="Cari bukti"
                    placeholder="Cari nama, kursus, atau cabang"
                />
                <ul class="divide-y">
                    <li
                        v-for="one in matching.slice(0, SHOWN)"
                        :key="one.enrollment_id"
                        class="flex flex-col gap-1 py-2"
                    >
                        <div class="flex flex-wrap items-center justify-between gap-2">
                            <span class="min-w-0 font-medium wrap-break-word">{{ one.name }} · {{ one.course }}</span>
                            <Badge :variant="one.status === 'overdue' ? 'destructive' : 'outline'">
                                {{ standingLabels[one.status] }}
                            </Badge>
                        </div>
                        <span class="text-sm wrap-break-word text-muted-foreground">
                            <template v-if="one.branch">{{ one.branch }} · </template>Versi {{ one.version }}, putaran
                            {{ one.round }} · ditugaskan
                            {{ formatDate(one.assigned_on) }}
                            <template v-if="one.completed_on"> · selesai {{ formatDate(one.completed_on) }}</template>
                            <template v-else-if="one.due_on"> · tenggat {{ formatDate(one.due_on) }}</template>
                            <template v-if="one.score !== null"> · nilai {{ one.score }}%</template>
                            <template v-if="one.expires_on">
                                · berlaku sampai {{ formatDate(one.expires_on) }}</template
                            >
                            <template v-if="one.serial"> · {{ one.serial }}</template>
                            <template v-if="one.left"> · sudah keluar</template>
                        </span>
                    </li>
                </ul>
                <p v-if="!matching.length" class="text-sm text-muted-foreground">Tidak ada yang cocok.</p>
                <p v-else-if="matching.length > SHOWN" class="text-sm text-muted-foreground">
                    Menampilkan {{ SHOWN }} dari {{ matching.length }}. Persempit pencarian atau unduh CSV.
                </p>
            </ReportSection>
        </TabsContent>

        <TabsContent value="sertifikat">
            <ReportSection
                title="Sertifikat jatuh tempo"
                hint="Yang sudah berakhir atau berakhir dalam 90 hari, untuk yang masih bekerja."
                :file="lmsRoutes.report('certificates')"
                :empty="!report.expiring.length"
            >
                <ul class="divide-y">
                    <li v-for="one in report.expiring" :key="one.certificate_id" class="flex flex-col py-2">
                        <span class="font-medium wrap-break-word">{{ one.name }} · {{ one.course }}</span>
                        <span
                            class="text-sm wrap-break-word"
                            :class="one.days < 0 ? 'text-destructive' : 'text-muted-foreground'"
                        >
                            {{ formatDate(one.expires_on) }} ({{ expiry(one.days) }})
                            <template v-if="one.reassigned"> · sudah ditugaskan ulang</template>
                            <template v-if="one.serial"> · {{ one.serial }}</template>
                        </span>
                    </li>
                </ul>
            </ReportSection>
        </TabsContent>
    </Tabs>
</template>
