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
import { formatDateTime } from '@/shared/lib/format';
import { useReceiptReader } from '../../composables/useAccounting';
import { randomSecret, readerProviderLabels, readerSummary, sandboxLabels, SECRET_MIN } from '../../schemas/labels';
import type { Reader } from '../../types';

const props = defineProps<{ tenant: string; reader: Reader; local_allowed: boolean }>();

const { form, shown, save } = useReceiptReader(props.tenant, props.reader);

const providers = Object.entries(readerProviderLabels).map(([value, label]) => ({ value, label }));
const sandboxes = Object.entries(sandboxLabels).map(([value, label]) => ({ value, label }));

function generate() {
    form.secret = randomSecret();
    shown.value = true;
}

const guide = {
    id: 'integrations-receipts',
    tour: [
        {
            target: 'status',
            title: 'Keadaan pembaca',
            text: 'Pembaca struk mati sampai ada yang menyalakannya. Selama mati, tidak ada berkas yang dikirim.',
        },
        {
            target: 'penyedia',
            title: 'Penyedia dan alamat',
            text: 'Uji coba tidak mengirim apa pun. Layanan sendiri menerima berkas struk di alamat https yang Anda isi, bertanda tangan.',
        },
        {
            target: 'pernyataan',
            title: 'Pernyataan',
            text: 'Menyalakan pembaca, atau mengganti layanan atau alamatnya, berarti Anda menyatakan perusahaan boleh mengirim berkas struk karyawan ke sana. Centang lagi setiap kali itu berubah.',
        },
    ],
    steps: [
        'Hasil baca hanya usulan untuk formulir klaim; karyawan dan penyetuju tetap memutuskan.',
        'Setiap berkas yang dikirim dicatat di jejak audit dengan ukuran dan sidik jarinya, tidak dengan isinya.',
        'Kalau layanan pembaca gagal, klaim tetap bisa diajukan seperti biasa.',
        'Kosongkan rahasia untuk tetap memakai yang tersimpan; isi untuk menggantinya.',
    ],
};
</script>

<template>
    <PageHeader
        :guide="guide"
        title="Pembaca struk"
        description="Ke mana berkas struk dikirim untuk dibaca, supaya formulir klaim bisa mengusulkan jumlah, tanggal, dan toko."
    />

    <div class="grid items-start gap-6 xl:grid-cols-[minmax(0,2fr)_minmax(0,1fr)]">
        <Card>
            <CardHeader>
                <h2 class="text-base font-medium">Penyedia pembaca</h2>
                <CardDescription>
                    Berkas struk keluar dari aplikasi ini ke alamat yang Anda isi. Pastikan penyedianya tepercaya.
                </CardDescription>
            </CardHeader>
            <CardContent>
                <form novalidate class="flex flex-col gap-4" @submit.prevent="save">
                    <div class="flex items-center gap-2">
                        <Checkbox
                            id="reader-enabled"
                            :model-value="form.enabled"
                            @update:model-value="form.enabled = $event === true"
                        />
                        <Label for="reader-enabled" class="font-normal">Nyalakan pembaca struk</Label>
                    </div>

                    <div class="flex flex-col gap-4" data-tour="penyedia">
                        <FormField
                            id="reader-provider"
                            v-slot="field"
                            label="Penyedia"
                            :error="form.errors.provider"
                            required
                        >
                            <OptionSelect
                                id="reader-provider"
                                v-model="form.provider"
                                :options="providers"
                                :aria-invalid="field.invalid"
                                :aria-describedby="field.describedby"
                            />
                        </FormField>

                        <FormField
                            v-if="form.provider === 'sandbox'"
                            id="reader-sandbox"
                            v-slot="field"
                            label="Jawaban uji coba"
                            hint="Penyedia uji coba menjawab dengan ini, tanpa mengirim berkas ke mana pun."
                            :error="form.errors.sandbox"
                        >
                            <OptionSelect
                                id="reader-sandbox"
                                v-model="form.sandbox"
                                :options="sandboxes"
                                :aria-invalid="field.invalid"
                                :aria-describedby="field.describedby"
                            />
                        </FormField>

                        <template v-else>
                            <FormField
                                id="reader-url"
                                v-slot="field"
                                label="Alamat"
                                :hint="
                                    local_allowed
                                        ? 'Pakai https. http hanya untuk localhost saat pengembangan.'
                                        : 'Harus https dan dapat dijangkau dari internet.'
                                "
                                :error="form.errors.url"
                                required
                            >
                                <Input
                                    id="reader-url"
                                    v-model="form.url"
                                    type="url"
                                    autocomplete="off"
                                    maxlength="500"
                                    placeholder="https://ocr.contoh.co.id/hrms/baca"
                                    :aria-invalid="field.invalid"
                                    :aria-describedby="field.describedby"
                                />
                            </FormField>

                            <div class="flex flex-col gap-2">
                                <FormField
                                    id="reader-secret"
                                    v-slot="field"
                                    label="Rahasia penandatangan"
                                    :hint="
                                        reader.has_secret
                                            ? `Sudah tersimpan. Kosongkan untuk tetap memakainya, atau isi untuk menggantinya (paling sedikit ${SECRET_MIN} karakter).`
                                            : `Paling sedikit ${SECRET_MIN} karakter.`
                                    "
                                    :error="form.errors.secret"
                                    :required="!reader.has_secret"
                                >
                                    <div class="flex gap-2">
                                        <Input
                                            id="reader-secret"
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
                                    Salin rahasia ini sekarang dan berikan kepada pengelola layanan pembaca. Setelah
                                    disimpan, rahasia tidak tampil lagi.
                                </Notice>
                            </div>
                        </template>
                    </div>

                    <div class="flex flex-col gap-1" data-tour="pernyataan">
                        <div class="flex items-start gap-2">
                            <Checkbox
                                id="reader-declared"
                                :model-value="form.declared"
                                @update:model-value="form.declared = $event === true"
                            />
                            <Label for="reader-declared" class="font-normal">
                                Saya menyatakan perusahaan boleh mengirim berkas struk karyawan ke penyedia ini.
                            </Label>
                        </div>
                        <p v-if="form.errors.declared" class="text-sm text-destructive" role="alert">
                            {{ form.errors.declared }}
                        </p>
                    </div>

                    <div class="flex flex-wrap gap-2">
                        <Button type="submit" :disabled="form.processing">
                            {{ form.processing ? 'Menyimpan…' : 'Simpan' }}
                        </Button>
                    </div>
                </form>
            </CardContent>
        </Card>

        <Card data-tour="status">
            <CardHeader>
                <h2 class="text-base font-medium">Keadaan sekarang</h2>
                <CardDescription>{{ readerSummary(reader) }}</CardDescription>
            </CardHeader>
            <CardContent class="flex flex-col gap-2 text-sm text-muted-foreground">
                <p v-if="reader.declared_at">
                    Pernyataan terakhir {{ formatDateTime(reader.declared_at) }}
                    <span v-if="reader.declaration_version">({{ reader.declaration_version }})</span>.
                </p>
                <p v-else>Belum ada pernyataan.</p>
            </CardContent>
        </Card>
    </div>
</template>
