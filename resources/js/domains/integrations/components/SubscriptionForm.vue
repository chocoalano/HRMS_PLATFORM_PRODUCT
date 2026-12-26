<script setup lang="ts">
import { computed } from 'vue';

import Notice from '@/shared/components/feedback/Notice.vue';
import FormField from '@/shared/components/layout/FormField.vue';
import { Badge } from '@/shared/components/ui/badge';
import { Button } from '@/shared/components/ui/button';
import { Checkbox } from '@/shared/components/ui/checkbox';
import { Input } from '@/shared/components/ui/input';
import { Label } from '@/shared/components/ui/label';
import {
    Sheet,
    SheetContent,
    SheetDescription,
    SheetFooter,
    SheetHeader,
    SheetTitle,
} from '@/shared/components/ui/sheet';
import { Spinner } from '@/shared/components/ui/spinner';
import { useSubscriptionForm } from '../composables/useSubscriptions';
import { eventClassLabels, eventClassTones } from '../schemas/labels';
import { classesOf, patternChoices } from '../schemas/subscription';
import type { CatalogEvent, SecretRules, Subscription } from '../types';
import SecretRefField from './SecretRefField.vue';

/**
 * A receiver for the tenant's events: its address, which events it asks for, and, when it is new, the
 * secret that signs for it. A secret is changed on its own, by rotating it.
 */
const props = defineProps<{
    tenant: string;
    events: CatalogEvent[];
    rules: SecretRules;
    localAllowed: boolean;
    subscription: Subscription | null;
    errors?: Record<string, string | undefined>;
}>();

const open = defineModel<boolean>('open', { default: false });

const { form, secret, confirmed, problems, save } = useSubscriptionForm(props.tenant, props.rules, props.subscription);
const problem = (field: 'name' | 'url' | 'patterns' | 'everything' | 'secret') =>
    problems.value[field] ?? (form.errors as Record<string, string | undefined>)[field] ?? props.errors?.[field];

const choices = computed(() => patternChoices(props.events));
const classes = computed(() => classesOf(form.patterns, props.events));
const everything = computed(() => form.patterns.includes('*'));

function toggle(pattern: string, on: boolean) {
    const rest = form.patterns.filter((one) => one !== pattern);
    form.patterns = on ? [...rest, pattern] : rest;
    if (pattern === '*' && !on) confirmed.value = false;
}

function submit() {
    save(() => {
        open.value = false;
    });
}
</script>

<template>
    <Sheet v-model:open="open">
        <SheetContent class="w-full overflow-y-auto sm:max-w-xl">
            <SheetHeader>
                <SheetTitle>{{ subscription ? 'Ubah langganan' : 'Langganan baru' }}</SheetTitle>
                <SheetDescription>
                    Penerima ini menerima event pilihan Anda yang terjadi sesudah langganan dibuat, masing-masing
                    dikirim sendiri dan bertanda tangan.
                </SheetDescription>
            </SheetHeader>

            <form novalidate class="flex flex-col gap-5 px-4" @submit.prevent="submit">
                <FormField id="subscription-name" v-slot="field" label="Nama" :error="problem('name')" required>
                    <Input
                        id="subscription-name"
                        v-model="form.name"
                        maxlength="120"
                        autocomplete="off"
                        placeholder="Gudang data"
                        :aria-invalid="field.invalid"
                        :aria-describedby="field.describedby"
                    />
                </FormField>

                <FormField
                    id="subscription-url"
                    v-slot="field"
                    label="Alamat penerima"
                    :hint="
                        localAllowed
                            ? 'Pakai https. http hanya untuk localhost saat pengembangan.'
                            : 'Harus https dan dapat dijangkau dari internet. Redirect tidak diikuti.'
                    "
                    :error="problem('url')"
                    required
                >
                    <Input
                        id="subscription-url"
                        v-model="form.url"
                        type="url"
                        maxlength="500"
                        autocomplete="off"
                        placeholder="https://penerima.contoh.co.id/hrms"
                        :aria-invalid="field.invalid"
                        :aria-describedby="field.describedby"
                    />
                </FormField>

                <div role="group" aria-labelledby="pattern-legend" class="flex flex-col gap-3" data-tour="pola">
                    <p id="pattern-legend" class="text-sm font-medium">
                        Event yang dikirim <span class="text-muted-foreground">(wajib)</span>
                    </p>
                    <p class="text-sm text-muted-foreground">
                        Pilih satu domain, event tertentu, atau semuanya. Paling banyak {{ rules.max_patterns }} pola.
                    </p>
                    <div class="flex items-center gap-2">
                        <Checkbox
                            id="pattern-all"
                            :model-value="everything"
                            @update:model-value="toggle('*', $event === true)"
                        />
                        <Label for="pattern-all" class="font-normal"
                            >Semua event (<code class="font-mono text-xs">*</code>)</Label
                        >
                    </div>
                    <div v-for="choice in choices" :key="choice.pattern" class="flex items-center gap-2">
                        <Checkbox
                            :id="`pattern-${choice.domain}`"
                            :model-value="form.patterns.includes(choice.pattern)"
                            @update:model-value="toggle(choice.pattern, $event === true)"
                        />
                        <Label :for="`pattern-${choice.domain}`" class="font-normal">
                            <code class="font-mono text-xs">{{ choice.pattern }}</code>
                            <span class="text-muted-foreground"> · {{ choice.count }} event</span>
                        </Label>
                    </div>
                    <p class="text-sm font-medium">Atau event tertentu</p>
                    <div class="flex max-h-56 flex-col gap-2 overflow-y-auto rounded-md border p-3">
                        <div v-for="event in events" :key="event.name" class="flex items-start gap-2">
                            <Checkbox
                                :id="`event-${event.name}`"
                                class="mt-0.5"
                                :model-value="form.patterns.includes(event.name)"
                                @update:model-value="toggle(event.name, $event === true)"
                            />
                            <Label :for="`event-${event.name}`" class="flex flex-col items-start gap-0 font-normal">
                                <span class="flex flex-wrap items-center gap-2">
                                    <code class="font-mono text-xs">{{ event.name }}</code>
                                    <Badge v-if="event.deprecated" variant="outline">Usang</Badge>
                                </span>
                                <span class="text-xs text-muted-foreground">{{ event.description }}</span>
                                <span v-if="event.deprecated" class="text-xs text-muted-foreground">{{
                                    event.deprecated
                                }}</span>
                            </Label>
                        </div>
                    </div>
                    <p v-if="problem('patterns')" class="text-sm text-destructive">{{ problem('patterns') }}</p>
                </div>

                <div v-if="classes.length || everything" class="flex flex-col gap-3">
                    <div class="flex flex-wrap items-center gap-2 text-sm">
                        <span>Data yang akan keluar:</span>
                        <Badge v-for="one in classes" :key="one" :variant="eventClassTones[one]">{{
                            eventClassLabels[one]
                        }}</Badge>
                    </div>
                    <Notice v-if="everything" tone="warning">
                        Semua event berarti juga data pribadi dan data keuangan ikut keluar ke alamat ini. Event usang
                        tidak ikut terkirim lewat pola luas; hanya yang disebut namanya.
                    </Notice>
                    <div v-if="everything" class="flex items-start gap-2">
                        <Checkbox
                            id="pattern-confirm"
                            class="mt-0.5"
                            :model-value="confirmed"
                            @update:model-value="confirmed = $event === true"
                        />
                        <Label for="pattern-confirm" class="font-normal"
                            >Saya setuju semua event ini dikirim ke penerima.</Label
                        >
                    </div>
                    <p v-if="problem('everything')" class="text-sm text-destructive">{{ problem('everything') }}</p>
                </div>

                <SecretRefField
                    v-if="!subscription"
                    id="subscription-secret"
                    v-model="secret.text"
                    v-model:mode="secret.mode"
                    :rules="rules"
                    :error="problem('secret')"
                />
                <p v-else class="text-sm text-muted-foreground">
                    Rahasia tidak diubah di sini. Ganti rahasia lewat Putar rahasia di kartu langganan.
                </p>

                <SheetFooter class="px-0">
                    <Button type="submit" :disabled="form.processing" :aria-busy="form.processing">
                        <Spinner v-if="form.processing" />
                        {{ subscription ? 'Simpan perubahan' : 'Simpan langganan' }}
                    </Button>
                </SheetFooter>
            </form>
        </SheetContent>
    </Sheet>
</template>
