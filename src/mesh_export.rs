//! Renderer-independent mesh export for OBJ and binary glTF (GLB).

use crate::mesh::Mesh3D;
use std::path::Path;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExportFormat {
    Obj,
    Gltf,
}

impl ExportFormat {
    pub fn label(self) -> &'static str {
        match self {
            Self::Obj => "OBJ",
            Self::Gltf => "glTF",
        }
    }

    pub fn extension(self) -> &'static str {
        match self {
            Self::Obj => "obj",
            Self::Gltf => "glb",
        }
    }

    pub fn filter_name(self) -> &'static str {
        match self {
            Self::Obj => "Wavefront OBJ mesh",
            Self::Gltf => "Binary glTF mesh",
        }
    }

    pub fn title(self) -> &'static str {
        match self {
            Self::Obj => "Export mesh as OBJ",
            Self::Gltf => "Export mesh as glTF",
        }
    }
}

#[derive(Debug, Default)]
struct PreparedMesh {
    vertices: Vec<[f32; 3]>,
    triangles: Vec<[u32; 3]>,
}

pub fn export_obj(mesh: &Mesh3D, path: &Path) -> std::io::Result<()> {
    std::fs::write(path, obj_string(mesh))
}

pub fn export_gltf(mesh: &Mesh3D, path: &Path) -> std::io::Result<()> {
    std::fs::write(path, glb_bytes(mesh))
}

pub fn obj_string(mesh: &Mesh3D) -> String {
    let prepared = prepare_mesh(mesh);
    let mut output = String::new();
    output.push_str("# GTA2 GMP Viewer mesh export\n");
    output.push_str("o mesh\n");

    for vertex in &prepared.vertices {
        let [x, y, z] = *vertex;
        output.push_str(&format!("v {x} {y} {z}\n"));
    }
    for triangle in &prepared.triangles {
        let [a, b, c] = *triangle;
        // OBJ vertex indices are one-based.
        output.push_str(&format!("f {} {} {}\n", a + 1, b + 1, c + 1));
    }
    output
}

pub fn glb_bytes(mesh: &Mesh3D) -> Vec<u8> {
    let prepared = prepare_mesh(mesh);
    if prepared.triangles.is_empty() {
        return write_glb(
            r#"{"asset":{"version":"2.0","generator":"GTA2 GMP Viewer"},"scene":0,"scenes":[{"nodes":[]}]}"#,
            None,
        );
    }

    let mut positions = Vec::with_capacity(prepared.vertices.len() * 12);
    let mut min = [f32::INFINITY; 3];
    let mut max = [f32::NEG_INFINITY; 3];
    for vertex in &prepared.vertices {
        for axis in 0..3 {
            min[axis] = min[axis].min(vertex[axis]);
            max[axis] = max[axis].max(vertex[axis]);
            positions.extend_from_slice(vertex[axis].to_le_bytes().as_slice());
        }
    }

    let mut indices = Vec::with_capacity(prepared.triangles.len() * 12);
    for triangle in &prepared.triangles {
        for index in triangle {
            indices.extend_from_slice(index.to_le_bytes().as_slice());
        }
    }

    let mut bin = positions;
    let positions_byte_len = bin.len();
    let indices_byte_len = indices.len();
    bin.extend_from_slice(&indices);
    let bin_len = bin.len();
    let padded_bin_len = bin_len.div_ceil(4) * 4;
    bin.resize(padded_bin_len, 0);

    let json = format!(
        concat!(
            "{{",
            "\"asset\":{{\"version\":\"2.0\",\"generator\":\"GTA2 GMP Viewer\"}},",
            "\"scene\":0,",
            "\"scenes\":[{{\"nodes\":[0]}}],",
            "\"nodes\":[{{\"mesh\":0}}],",
            "\"meshes\":[{{",
            "\"name\":\"mesh\",",
            "\"primitives\":[{{",
            "\"attributes\":{{\"POSITION\":0}},",
            "\"indices\":1,",
            "\"mode\":4",
            "}}]",
            "}}],",
            "\"buffers\":[{{\"byteLength\":{bin_len}}}],",
            "\"bufferViews\":[",
            "{{",
            "\"buffer\":0,",
            "\"byteOffset\":0,",
            "\"byteLength\":{positions_byte_len},",
            "\"target\":34962",
            "}},",
            "{{",
            "\"buffer\":0,",
            "\"byteOffset\":{positions_byte_len},",
            "\"byteLength\":{indices_byte_len},",
            "\"target\":34963",
            "}}",
            "],",
            "\"accessors\":[",
            "{{",
            "\"bufferView\":0,",
            "\"byteOffset\":0,",
            "\"componentType\":5126,",
            "\"count\":{vertex_count},",
            "\"type\":\"VEC3\",",
            "\"min\":[{min_x},{min_y},{min_z}],",
            "\"max\":[{max_x},{max_y},{max_z}]",
            "}},",
            "{{",
            "\"bufferView\":1,",
            "\"byteOffset\":0,",
            "\"componentType\":5125,",
            "\"count\":{index_count},",
            "\"type\":\"SCALAR\"",
            "}}",
            "]",
            "}}"
        ),
        bin_len = bin_len,
        positions_byte_len = positions_byte_len,
        indices_byte_len = indices_byte_len,
        vertex_count = prepared.vertices.len(),
        index_count = prepared.triangles.len() * 3,
        min_x = min[0],
        min_y = min[1],
        min_z = min[2],
        max_x = max[0],
        max_y = max[1],
        max_z = max[2],
    );

    write_glb(&json, Some(&bin[..bin_len]))
}

fn prepare_mesh(mesh: &Mesh3D) -> PreparedMesh {
    let mut remap = vec![None; mesh.vertices.len()];
    let mut prepared = PreparedMesh::default();

    for source_triangle in mesh.indices.as_chunks::<3>().0 {
        let mut output_triangle = [0; 3];
        let mut complete = true;
        for corner in 0..3 {
            let source_index = source_triangle[corner] as usize;
            let Some(source) = mesh.vertices.get(source_index) else {
                complete = false;
                break;
            };
            let position = source.position;
            if !position.iter().all(|value| value.is_finite()) {
                complete = false;
                break;
            }

            let output_index = if let Some(index) = remap[source_index] {
                index
            } else {
                let index = prepared.vertices.len() as u32;
                prepared.vertices.push(position);
                remap[source_index] = Some(index);
                index
            };
            output_triangle[corner] = output_index;
        }
        if complete {
            prepared.triangles.push(output_triangle);
        }
    }

    prepared
}

fn write_glb(json: &str, bin: Option<&[u8]>) -> Vec<u8> {
    let mut json_chunk = json.as_bytes().to_vec();
    while !json_chunk.len().is_multiple_of(4) {
        json_chunk.push(b' ');
    }

    let mut bin_chunk = bin.map(<[u8]>::to_vec).unwrap_or_default();
    if bin.is_some() {
        while !bin_chunk.len().is_multiple_of(4) {
            bin_chunk.push(0);
        }
    }

    let bin_chunk_len = if bin.is_some() { bin_chunk.len() } else { 0 };
    let total_len = 12 + 8 + json_chunk.len() + if bin.is_some() { 8 + bin_chunk_len } else { 0 };
    let mut output = Vec::with_capacity(total_len);
    output.extend_from_slice(b"glTF");
    output.extend_from_slice(&2_u32.to_le_bytes());
    output.extend_from_slice(&(total_len as u32).to_le_bytes());
    output.extend_from_slice(&(json_chunk.len() as u32).to_le_bytes());
    output.extend_from_slice(b"JSON");
    output.extend_from_slice(&json_chunk);
    if bin.is_some() {
        output.extend_from_slice(&(bin_chunk_len as u32).to_le_bytes());
        output.extend_from_slice(b"BIN\0");
        output.extend_from_slice(&bin_chunk);
    }
    output
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mesh::FaceKind;

    fn one_quad() -> Mesh3D {
        let mut mesh = Mesh3D::default();
        mesh.push_quad_in_cell(
            [
                [0.0, 0.0, 0.0],
                [1.0, 0.0, 0.0],
                [1.0, 1.0, 0.0],
                [0.0, 1.0, 0.0],
            ],
            FaceKind::Lid,
            [0, 0, 0],
        );
        mesh
    }

    #[test]
    fn obj_exports_referenced_vertices_and_one_based_triangles() {
        let output = obj_string(&one_quad());
        let vertices = output.lines().filter(|line| line.starts_with("v ")).count();
        let faces = output.lines().filter(|line| line.starts_with("f ")).count();
        assert_eq!(vertices, 4);
        assert_eq!(faces, 2);
        assert!(output.contains("f 1 2 3"), "{output}");
        assert!(output.contains("f 1 3 4"), "{output}");
    }

    #[test]
    fn obj_exports_empty_mesh() {
        let output = obj_string(&Mesh3D::default());
        assert!(!output.lines().any(|line| line.starts_with("v ")));
        assert!(!output.lines().any(|line| line.starts_with("f ")));
    }

    #[test]
    fn gltf_exports_valid_binary_gltf_triangles() {
        let output = glb_bytes(&one_quad());
        assert_eq!(&output[0..4], b"glTF");
        assert_eq!(u32::from_le_bytes(output[4..8].try_into().unwrap()), 2);
        assert_eq!(
            u32::from_le_bytes(output[8..12].try_into().unwrap()) as usize,
            output.len()
        );

        let json_len = u32::from_le_bytes(output[12..16].try_into().unwrap()) as usize;
        assert_eq!(&output[16..20], b"JSON");
        let json_start = 20;
        let json_end = json_start + json_len;
        let json = std::str::from_utf8(&output[json_start..json_end])
            .unwrap()
            .trim_end();
        assert!(json.contains("\"version\":\"2.0\""), "{json}");
        assert!(
            json.contains(
                "\"primitives\":[{\"attributes\":{\"POSITION\":0},\"indices\":1,\"mode\":4}]"
            ),
            "{json}"
        );
        assert!(json.contains("\"count\":4,\"type\":\"VEC3\""), "{json}");
        assert!(json.contains("\"count\":6,\"type\":\"SCALAR\""), "{json}");
        assert!(json.contains("\"componentType\":5125"), "{json}");
        assert!(json.contains("\"byteLength\":48"), "{json}");
        assert!(json.contains("\"byteLength\":24"), "{json}");

        let bin_len =
            u32::from_le_bytes(output[json_end..json_end + 4].try_into().unwrap()) as usize;
        assert_eq!(&output[json_end + 4..json_end + 8], b"BIN\0");
        let bin_start = json_end + 8;
        let bin = &output[bin_start..bin_start + bin_len];
        let positions_len = 4 * 3 * 4;
        let indices = &bin[positions_len..positions_len + 24];
        let indices: Vec<u32> = indices
            .as_chunks::<4>()
            .0
            .iter()
            .map(|chunk| u32::from_le_bytes(*chunk))
            .collect();
        assert_eq!(indices, vec![0, 1, 2, 0, 2, 3]);
        assert_eq!(bin_len, positions_len + 24);
    }

    #[test]
    fn gltf_exports_empty_scene() {
        let output = glb_bytes(&Mesh3D::default());
        let json_len = u32::from_le_bytes(output[12..16].try_into().unwrap()) as usize;
        let json_start = 20;
        let json_end = json_start + json_len;
        let json = std::str::from_utf8(&output[json_start..json_end])
            .unwrap()
            .trim_end();
        assert!(json.contains("\"scenes\":[{\"nodes\":[]}]"), "{json}");
        assert_eq!(
            u32::from_le_bytes(output[8..12].try_into().unwrap()) as usize,
            output.len()
        );
    }
}
