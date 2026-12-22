<script setup lang="ts">
import { employeeRoutes } from '../api/routes';
import { ClockIcon, UserCheckIcon, UserMinusIcon, UserXIcon, UsersIcon } from '@lucide/vue';

import Stat from '@/shared/components/layout/Stat.vue';
import Stats from '@/shared/components/layout/Stats.vue';
import type { StatusCounts } from '../types';

/** The figures the overview and the list share; each opens the list filtered to what it counts. */
defineProps<{ counts: StatusCounts }>();
</script>

<template>
    <Stats>
        <Stat
            label="Total karyawan"
            :value="counts.all"
            :hint="counts.incoming > 0 ? 'Di luar yang belum mulai' : 'Semua status'"
            :icon="UsersIcon"
            :href="employeeRoutes.list"
        />
        <Stat
            label="Aktif"
            :value="counts.active"
            hint="Sedang bekerja"
            :icon="UserCheckIcon"
            :href="employeeRoutes.withStatus('active')"
        />
        <Stat
            label="Tidak aktif"
            :value="counts.inactive"
            hint="Sementara tidak bekerja"
            :icon="UserMinusIcon"
            :tone="counts.inactive > 0 ? 'warning' : 'default'"
            :href="employeeRoutes.withStatus('inactive')"
        />
        <Stat
            label="Berhenti"
            :value="counts.terminated"
            hint="Sudah tidak bekerja"
            :icon="UserXIcon"
            :tone="counts.terminated > 0 ? 'danger' : 'default'"
            :href="employeeRoutes.withStatus('terminated')"
        />
        <Stat
            v-if="counts.resigned > 0"
            label="Mengundurkan diri"
            :value="counts.resigned"
            hint="Sudah tidak bekerja"
            :icon="UserXIcon"
            :href="employeeRoutes.withStatus('resigned')"
        />
        <Stat
            v-if="counts.incoming > 0"
            label="Belum mulai"
            :value="counts.incoming"
            hint="Menunggu hari pertama"
            :icon="ClockIcon"
            :href="employeeRoutes.withStatus('incoming')"
        />
    </Stats>
</template>
