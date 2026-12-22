<script setup lang="ts">
import { DownloadIcon } from '@lucide/vue';

import { Badge } from '@/shared/components/ui/badge';
import { Button } from '@/shared/components/ui/button';
import { formatDate } from '@/shared/lib/format';
import { lmsRoutes } from '../api/lms';
import type { CertificateRow } from '../types/lms';

/** One certificate; `named` says whose it is. */
defineProps<{ certificate: CertificateRow; named?: boolean }>();
</script>

<template>
    <div class="flex min-w-0 flex-col gap-2">
        <div class="flex flex-wrap items-center gap-2">
            <p class="font-medium break-words">{{ certificate.course }}</p>
            <Badge v-if="certificate.expired" variant="destructive">Sudah berakhir</Badge>
        </div>
        <p v-if="named" class="text-sm break-words">
            {{ certificate.employee_name }} ({{ certificate.employee_number }})
        </p>
        <p class="text-sm text-muted-foreground">
            Terbit {{ formatDate(certificate.issued_on) }} ·
            <template v-if="certificate.expires_on">berlaku sampai {{ formatDate(certificate.expires_on) }}</template>
            <template v-else>tanpa batas waktu</template>
            <template v-if="certificate.score !== null"> · nilai {{ certificate.score }}%</template>
            · versi {{ certificate.version }}
        </p>
        <p class="font-mono text-sm break-all">{{ certificate.serial }}</p>
        <Button as-child variant="outline" size="sm" class="self-start">
            <a
                :href="lmsRoutes.certificateFile(certificate.id)"
                download
                :aria-label="`Unduh PDF sertifikat ${certificate.course}`"
            >
                <DownloadIcon aria-hidden="true" />
                Unduh PDF
            </a>
        </Button>
    </div>
</template>
