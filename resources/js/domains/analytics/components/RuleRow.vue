<script setup lang="ts">
import { computed } from 'vue';

import { Badge } from '@/shared/components/ui/badge';
import { Button } from '@/shared/components/ui/button';
import { Input } from '@/shared/components/ui/input';
import { Spinner } from '@/shared/components/ui/spinner';
import { TableCell, TableRow } from '@/shared/components/ui/table';
import { formatDateTime } from '@/shared/lib/format';
import { useRetentionRule } from '../composables/useGovernance';
import type { AuditCan, RetentionLimits, RetentionRule } from '../types';

/** How long the rows of one category are kept. Whoever keeps the trail may change it; others read it. */
const props = defineProps<{ tenant: string; rule: RetentionRule; limits: RetentionLimits; can: AuditCan }>();

const { form, problem, save } = useRetentionRule(props.tenant, props.rule.category, props.rule.years, props.limits);
const error = computed(() => problem.value ?? form.errors.years);
</script>

<template>
    <TableRow>
        <TableCell class="align-top font-medium">{{ rule.label }}</TableCell>
        <TableCell class="align-top">
            <Badge v-if="rule.years === null" variant="outline">Belum diatur</Badge>
            <template v-else>{{ rule.years }} tahun</template>
        </TableCell>
        <TableCell class="align-top text-sm text-muted-foreground">
            <template v-if="rule.set_by && rule.updated_at">
                {{ rule.set_by }}, {{ formatDateTime(rule.updated_at) }}
            </template>
            <template v-else>-</template>
        </TableCell>
        <TableCell v-if="can.manage" class="align-top">
            <form class="flex items-start gap-2" @submit.prevent="save">
                <div class="flex flex-col gap-1">
                    <Input
                        v-model="form.years"
                        inputmode="numeric"
                        class="w-24"
                        :aria-label="`Masa simpan ${rule.label} dalam tahun`"
                        :aria-invalid="error ? true : undefined"
                    />
                    <p v-if="error" class="max-w-48 text-xs text-destructive">{{ error }}</p>
                </div>
                <Button
                    type="submit"
                    size="sm"
                    variant="outline"
                    :disabled="form.processing"
                    :aria-busy="form.processing"
                >
                    <Spinner v-if="form.processing" />
                    Simpan masa simpan
                </Button>
            </form>
        </TableCell>
    </TableRow>
</template>
