<script setup lang="ts">
import { DicesIcon } from '@lucide/vue';

import Notice from '@/shared/components/feedback/Notice.vue';
import FormField from '@/shared/components/layout/FormField.vue';
import PageHeader from '@/shared/components/layout/PageHeader.vue';
import { Button } from '@/shared/components/ui/button';
import { Card, CardContent, CardDescription, CardHeader } from '@/shared/components/ui/card';
import { Checkbox } from '@/shared/components/ui/checkbox';
import { Input } from '@/shared/components/ui/input';
import { Label } from '@/shared/components/ui/label';
import { OptionSelect } from '@/shared/components/ui/select';
import { Textarea } from '@/shared/components/ui/textarea';
import { formatDateTime } from '@/shared/lib/format';
import { randomSecret, SECRET_MIN } from '@/domains/integrations';
import { usePolicy } from '../../composables/useEarnedWage';
import {
    feeBearerLabels,
    feeKindLabels,
    feeText,
    NOT_A_PROVIDER,
    providerLabels,
    sandboxLabels,
} from '../../schemas/labels';
import type { Policy } from '../../types';
import { useAppName } from '@/shared/composables/useAppName';

const { appName, nameApp } = useAppName();

const props = defineProps<{ tenant: string; policy: Policy; declaration: string; local_allowed: boolean }>();

const { form, shown, save } = usePolicy(props.tenant, props.policy);

const options = (labels: Record<string, string>) => Object.entries(labels).map(([value, label]) => ({ value, label }));
const providers = options(providerLabels);
const sandboxes = options(sandboxLabels);
const feeKinds = options(feeKindLabels);
const feeBearers = options(feeBearerLabels);

function generate() {
    form.secret = randomSecret();
    shown.value = true;
}

const guide = {
    id: 'earned-wage-settings',
    tour: [
        {
            target: 'aktif',
            title: 'Menyalakan fitur',
            text: 'Mati sampai ada yang menyalakannya dan mencentang pernyataan izin dan perjanjian dengan penyedia. Mengganti penyedia atau alamatnya perlu dicentang lagi.',
        },
        {
            target: 'aturan',
            title: 'Batas dan biaya',
            text: 'Persen upah terhasil, jumlah minimum dan maksimum, banyaknya penarikan per periode, masa kerja, dan biaya.',
        },
        {
            target: 'penyedia',
            title: 'Penyedia',
            text: 'Uji coba tidak mengirim apa pun. Penyedia sendiri dipanggil di alamat https, bertanda tangan.',
        },
    ],
    steps: [
        'Mengubah aturan yang dibaca karyawan (batas persen, biaya, syarat tambahan) menaikkan versi syarat; karyawan menyetujui lagi sebelum menarik.',
        'Biaya persen ditulis dalam basis poin: 150 berarti 1,5%.',
        'Kosongkan rahasia untuk tetap memakai yang tersimpan; isi untuk menggantinya.',
        'Pernyataan dicatat di jejak audit beserta versinya.',
    ],
};
</script>

<template>
    <PageHeader
        :guide="guide"
        title="Aturan penarikan upah"
        description="Kapan karyawan boleh menarik sebagian upah sebelum gajian, seberapa banyak, dan lewat penyedia mana."
    />

    <Notice tone="info" class="mb-6">{{ nameApp(NOT_A_PROVIDER) }}</Notice>

    <form novalidate class="flex flex-col gap-6" @submit.prevent="save">
        <Card data-tour="aktif">
            <CardHeader>
                <h2 class="text-base font-medium">Penyalaan</h2>
                <CardDescription>
                    {{
                        policy.declared_at
                            ? `Pernyataan terakhir ${formatDateTime(policy.declared_at)} (${policy.declaration_version}).`
                            : 'Belum ada pernyataan.'
                    }}
                </CardDescription>
            </CardHeader>
            <CardContent class="flex flex-col gap-4">
                <div class="flex items-center gap-2">
                    <Checkbox
                        id="ew-enabled"
                        :model-value="form.enabled"
                        @update:model-value="form.enabled = $event === true"
                    />
                    <Label for="ew-enabled" class="font-normal">Nyalakan penarikan upah lebih awal</Label>
                </div>
                <div class="flex flex-col gap-1">
                    <div class="flex items-start gap-2">
                        <Checkbox
                            id="ew-declared"
                            :model-value="form.declared"
                            @update:model-value="form.declared = $event === true"
                        />
                        <Label for="ew-declared" class="font-normal">
                            Saya menyatakan perusahaan memegang izin yang diperlukan dan perjanjian dengan penyedia
                            penarikan upah ({{ declaration }}).
                        </Label>
                    </div>
                    <p v-if="form.errors.declared" class="text-sm text-destructive" role="alert">
                        {{ form.errors.declared }}
                    </p>
                </div>
            </CardContent>
        </Card>

        <Card data-tour="aturan">
            <CardHeader>
                <h2 class="text-base font-medium">Batas dan biaya</h2>
                <CardDescription>{{ feeText(policy) }}</CardDescription>
            </CardHeader>
            <CardContent class="grid gap-4 sm:grid-cols-2 xl:grid-cols-3">
                <FormField
                    id="ew-cap"
                    v-slot="field"
                    label="Batas upah terhasil (%)"
                    :error="form.errors.percent_cap"
                    required
                >
                    <Input
                        id="ew-cap"
                        v-model="form.percent_cap"
                        inputmode="numeric"
                        :aria-invalid="field.invalid"
                        :aria-describedby="field.describedby"
                    />
                </FormField>
                <FormField id="ew-min" v-slot="field" label="Minimum (Rp)" :error="form.errors.min_amount" required>
                    <Input
                        id="ew-min"
                        v-model="form.min_amount"
                        inputmode="numeric"
                        :aria-invalid="field.invalid"
                        :aria-describedby="field.describedby"
                    />
                </FormField>
                <FormField id="ew-max" v-slot="field" label="Maksimum (Rp)" :error="form.errors.max_amount" required>
                    <Input
                        id="ew-max"
                        v-model="form.max_amount"
                        inputmode="numeric"
                        :aria-invalid="field.invalid"
                        :aria-describedby="field.describedby"
                    />
                </FormField>
                <FormField
                    id="ew-times"
                    v-slot="field"
                    label="Penarikan per periode"
                    :error="form.errors.max_per_period"
                    required
                >
                    <Input
                        id="ew-times"
                        v-model="form.max_per_period"
                        inputmode="numeric"
                        :aria-invalid="field.invalid"
                        :aria-describedby="field.describedby"
                    />
                </FormField>
                <FormField
                    id="ew-service"
                    v-slot="field"
                    label="Masa kerja minimal (bulan)"
                    :error="form.errors.min_service_months"
                    required
                >
                    <Input
                        id="ew-service"
                        v-model="form.min_service_months"
                        inputmode="numeric"
                        :aria-invalid="field.invalid"
                        :aria-describedby="field.describedby"
                    />
                </FormField>
                <FormField id="ew-fee-kind" v-slot="field" label="Jenis biaya" :error="form.errors.fee_kind" required>
                    <OptionSelect
                        id="ew-fee-kind"
                        v-model="form.fee_kind"
                        :options="feeKinds"
                        :aria-invalid="field.invalid"
                        :aria-describedby="field.describedby"
                    />
                </FormField>
                <FormField
                    id="ew-fee-value"
                    v-slot="field"
                    label="Nilai biaya"
                    hint="Rupiah untuk biaya tetap; basis poin untuk persen (150 = 1,5%)."
                    :error="form.errors.fee_value"
                    required
                >
                    <Input
                        id="ew-fee-value"
                        v-model="form.fee_value"
                        inputmode="numeric"
                        :aria-invalid="field.invalid"
                        :aria-describedby="field.describedby"
                    />
                </FormField>
                <FormField
                    id="ew-fee-bearer"
                    v-slot="field"
                    label="Penanggung biaya"
                    :error="form.errors.fee_bearer"
                    required
                >
                    <OptionSelect
                        id="ew-fee-bearer"
                        v-model="form.fee_bearer"
                        :options="feeBearers"
                        :aria-invalid="field.invalid"
                        :aria-describedby="field.describedby"
                    />
                </FormField>
                <FormField
                    id="ew-terms"
                    v-slot="field"
                    class="sm:col-span-2 xl:col-span-3"
                    label="Syarat tambahan"
                    hint="Dibaca karyawan di bawah syarat otomatis. Mengubahnya menaikkan versi syarat."
                    :error="form.errors.terms_text"
                >
                    <Textarea
                        id="ew-terms"
                        v-model="form.terms_text"
                        maxlength="2000"
                        :aria-invalid="field.invalid"
                        :aria-describedby="field.describedby"
                    />
                </FormField>
            </CardContent>
        </Card>

        <Card data-tour="penyedia">
            <CardHeader>
                <h2 class="text-base font-medium">Penyedia</h2>
                <CardDescription>
                    Uang karyawan dicairkan penyedia ini. {{ appName }} hanya mengirim permintaan bertanda tangan dan
                    mencatat jawabannya.
                </CardDescription>
            </CardHeader>
            <CardContent class="flex flex-col gap-4">
                <FormField id="ew-provider" v-slot="field" label="Penyedia" :error="form.errors.provider" required>
                    <OptionSelect
                        id="ew-provider"
                        v-model="form.provider"
                        :options="providers"
                        :aria-invalid="field.invalid"
                        :aria-describedby="field.describedby"
                    />
                </FormField>

                <FormField
                    v-if="form.provider === 'sandbox'"
                    id="ew-sandbox"
                    v-slot="field"
                    label="Jawaban uji coba"
                    hint="Penyedia uji coba menjawab dengan ini tanpa mengirim apa pun."
                    :error="form.errors.sandbox"
                >
                    <OptionSelect
                        id="ew-sandbox"
                        v-model="form.sandbox"
                        :options="sandboxes"
                        :aria-invalid="field.invalid"
                        :aria-describedby="field.describedby"
                    />
                </FormField>

                <template v-else>
                    <FormField
                        id="ew-url"
                        v-slot="field"
                        label="Alamat penyedia"
                        :hint="
                            local_allowed
                                ? 'Pakai https. http hanya untuk localhost saat pengembangan.'
                                : 'Harus https dan dapat dijangkau dari internet.'
                        "
                        :error="form.errors.provider_url"
                        required
                    >
                        <Input
                            id="ew-url"
                            v-model="form.provider_url"
                            type="url"
                            autocomplete="off"
                            maxlength="500"
                            placeholder="https://penyedia.contoh.co.id/hrms/ewa"
                            :aria-invalid="field.invalid"
                            :aria-describedby="field.describedby"
                        />
                    </FormField>
                    <div class="flex flex-col gap-2">
                        <FormField
                            id="ew-secret"
                            v-slot="field"
                            label="Rahasia penandatangan"
                            :hint="
                                policy.has_secret
                                    ? `Sudah tersimpan. Kosongkan untuk tetap memakainya, atau isi untuk menggantinya (paling sedikit ${SECRET_MIN} karakter).`
                                    : `Paling sedikit ${SECRET_MIN} karakter.`
                            "
                            :error="form.errors.secret"
                            :required="!policy.has_secret"
                        >
                            <div class="flex gap-2">
                                <Input
                                    id="ew-secret"
                                    v-model="form.secret"
                                    :type="shown ? 'text' : 'password'"
                                    autocomplete="new-password"
                                    maxlength="200"
                                    spellcheck="false"
                                    :aria-invalid="field.invalid"
                                    :aria-describedby="field.describedby"
                                />
                                <Button type="button" variant="outline" @click="generate">
                                    <DicesIcon aria-hidden="true" />
                                    Buat acak
                                </Button>
                            </div>
                        </FormField>
                        <Notice v-if="shown" tone="warning">
                            Salin rahasia ini sekarang dan berikan kepada penyedia. Setelah disimpan, rahasia tidak
                            tampil lagi.
                        </Notice>
                    </div>
                </template>
            </CardContent>
        </Card>

        <div>
            <Button type="submit" :disabled="form.processing">{{ form.processing ? 'Menyimpan…' : 'Simpan' }}</Button>
        </div>
    </form>
</template>
