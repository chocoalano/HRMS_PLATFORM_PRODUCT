<script setup lang="ts">
import { Trash2Icon } from '@lucide/vue';
import { computed } from 'vue';

import Notice from '@/shared/components/feedback/Notice.vue';
import FormField from '@/shared/components/layout/FormField.vue';
import PeoplePicker from '@/shared/components/layout/PeoplePicker.vue';
import { Button } from '@/shared/components/ui/button';
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from '@/shared/components/ui/card';
import { DatePicker } from '@/shared/components/ui/date-picker';
import { OptionSelect } from '@/shared/components/ui/select';
import { Spinner } from '@/shared/components/ui/spinner';
import { formatDate } from '@/shared/lib/format';
import { useEnrollmentForm, useRuleForm } from '../composables/useAssignment';
import { options, ruleLabels } from '../schemas/lms';
import type { PersonOption, Rule, RuleKind } from '../types/lms';

const props = defineProps<{
    tenant: string;
    course: number;
    published: boolean;
    archived: boolean;
    rules: Rule[];
    people: PersonOption[];
    departments: string[];
    branches: string[];
    positions: string[];
    busy?: boolean;
}>();

defineEmits<{ removeRule: [rule: Rule] }>();

const rule = useRuleForm(props.tenant, () => props.course);
const manual = useEnrollmentForm(props.tenant, () => props.course);

const kinds = options(ruleLabels);
const names = computed(() => {
    const lists = { department: props.departments, branch: props.branches, position: props.positions, new_hire: [] };

    return lists[rule.form.kind].map((name) => ({ value: name, label: name }));
});

const describe = (one: Rule) =>
    one.kind === 'new_hire'
        ? `Orientasi: karyawan yang masuk sejak ${formatDate(one.joined_since ?? '')}`
        : `${ruleLabels[one.kind]}: ${one.value}`;
</script>

<template>
    <div class="flex flex-col gap-4">
        <Notice v-if="archived" tone="warning">
            Kursus diarsipkan: tidak ada penugasan baru. Yang sudah ditugasi tetap bisa belajar.
        </Notice>
        <Notice v-else-if="!published" tone="info">
            Kursus belum terbit. Aturan boleh disusun sekarang dan berlaku begitu diterbitkan.
        </Notice>

        <Card>
            <CardHeader>
                <CardTitle>Aturan penugasan otomatis</CardTitle>
                <CardDescription>
                    Diterapkan saat disimpan dan diperiksa tiap hari. Karyawan yang belum mulai atau sudah keluar tidak
                    ditugasi.
                </CardDescription>
            </CardHeader>
            <CardContent class="flex flex-col gap-4">
                <p v-if="!rules.length" class="text-sm text-muted-foreground">Belum ada aturan.</p>
                <ul v-else class="divide-y">
                    <li v-for="one in rules" :key="one.id" class="flex items-center justify-between gap-2 py-2">
                        <span class="min-w-0 break-words">{{ describe(one) }}</span>
                        <Button
                            size="icon-sm"
                            variant="ghost"
                            :disabled="busy"
                            :aria-label="`Hapus aturan ${describe(one)}`"
                            @click="$emit('removeRule', one)"
                        >
                            <Trash2Icon />
                        </Button>
                    </li>
                </ul>
                <form
                    v-if="!archived"
                    novalidate
                    class="grid grid-cols-1 items-start gap-4 sm:grid-cols-[1fr_1fr_auto]"
                    @submit.prevent="rule.save"
                >
                    <FormField id="rule-kind" v-slot="field" label="Jenis aturan" :error="rule.form.errors.kind">
                        <OptionSelect
                            id="rule-kind"
                            :model-value="rule.form.kind"
                            class="w-full"
                            :options="kinds"
                            :aria-describedby="field.describedby"
                            @update:model-value="(value) => rule.choose(value as RuleKind)"
                        />
                    </FormField>
                    <FormField
                        v-if="rule.form.kind === 'new_hire'"
                        id="rule-since"
                        v-slot="field"
                        label="Masuk sejak"
                        hint="Kosongkan untuk yang masuk mulai hari ini."
                        :error="rule.form.errors.joined_since || rule.form.errors.value"
                    >
                        <DatePicker
                            id="rule-since"
                            v-model="rule.form.joined_since"
                            :aria-describedby="field.describedby"
                        />
                    </FormField>
                    <FormField
                        v-else
                        id="rule-value"
                        v-slot="field"
                        :label="ruleLabels[rule.form.kind]"
                        :error="rule.form.errors.value"
                    >
                        <OptionSelect
                            id="rule-value"
                            v-model="rule.form.value"
                            class="w-full"
                            :options="names"
                            :aria-describedby="field.describedby"
                        />
                    </FormField>
                    <Button type="submit" class="sm:mt-5.5" :disabled="rule.form.processing">
                        <Spinner v-if="rule.form.processing" />
                        Tambah aturan
                    </Button>
                </form>
            </CardContent>
        </Card>

        <Card v-if="!archived && published">
            <CardHeader>
                <CardTitle>Tugaskan langsung</CardTitle>
                <CardDescription> Tanpa tenggat di sini, tenggat mengikuti pengaturan kursus. </CardDescription>
            </CardHeader>
            <CardContent>
                <form novalidate class="flex flex-col gap-4" @submit.prevent="manual.save">
                    <FormField id="assign-people" label="Karyawan" :error="manual.form.errors.employee_ids">
                        <PeoplePicker id="assign-people" v-model="manual.form.employee_ids" :people="people" />
                    </FormField>
                    <FormField id="assign-due" v-slot="field" label="Tenggat" :error="manual.form.errors.due_on">
                        <DatePicker
                            id="assign-due"
                            v-model="manual.form.due_on"
                            :aria-describedby="field.describedby"
                        />
                    </FormField>
                    <Button type="submit" class="self-start" :disabled="manual.form.processing || !manual.ready.value">
                        <Spinner v-if="manual.form.processing" />
                        Tugaskan
                    </Button>
                </form>
            </CardContent>
        </Card>
    </div>
</template>
